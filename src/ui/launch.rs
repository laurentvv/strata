//! How the window is drawn. OpenGL is tried first (light and fast); when it cannot be set up (virtual
//! machines such as Hyper-V, remote sessions, very old drivers) the window is drawn through DirectX 12
//! (which has a WARP software adapter on Windows 10+). When neither OpenGL 2.0+ nor DirectX 12 is
//! available (Windows Server 2012 / 2012 R2, RDP without a GPU, bare VMs), Strata falls back to its
//! pure CPU software renderer (`winit` + `softbuffer` over GDI).

use eframe::egui_wgpu::{NativeAdapterSelectorMethod, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::{egui, wgpu};
use std::sync::{Arc, Mutex, OnceLock};

/// `--renderer`: which drawing back-end to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RendererChoice {
    /// OpenGL, then DirectX 12, then pure CPU software rendering.
    #[default]
    Auto,
    OpenGl,
    /// DirectX 12, graphics card first.
    DirectX,
    /// Pure CPU software rendering (`winit` + `softbuffer`).
    Software,
}

impl RendererChoice {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "opengl" => Self::OpenGl,
            "directx" => Self::DirectX,
            "software" => Self::Software,
            _ => return None,
        })
    }
}

/// One way of drawing the window to try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    /// `fail`: make the OpenGL set-up fail on purpose (`--simulate-no-opengl` or `--simulate-no-gpu`).
    OpenGl { fail: bool },
    /// `fail`: make the DirectX 12 adapter selection fail on purpose (`--simulate-no-gpu`).
    DirectX { fail: bool },
    /// Pure CPU software rendering (`softbuffer`), requiring neither OpenGL nor DirectX 12.
    Software,
}

impl Attempt {
    pub fn name(self) -> &'static str {
        match self {
            Attempt::OpenGl { .. } => "OpenGL",
            Attempt::DirectX { .. } => "DirectX 12",
            Attempt::Software => "CPU software",
        }
    }
}

/// The attempts, in order, for a choice. `Auto` ends with CPU software rendering so the window opens everywhere.
pub fn attempts(choice: RendererChoice, simulate_no_opengl: bool, simulate_no_gpu: bool) -> Vec<Attempt> {
    let fail_gl = simulate_no_opengl || simulate_no_gpu;
    match choice {
        RendererChoice::Auto => vec![Attempt::OpenGl { fail: fail_gl }, Attempt::DirectX { fail: simulate_no_gpu }, Attempt::Software],
        RendererChoice::OpenGl => vec![Attempt::OpenGl { fail: fail_gl }],
        RendererChoice::DirectX => vec![Attempt::DirectX { fail: simulate_no_gpu }],
        RendererChoice::Software => vec![Attempt::Software],
    }
}

/// Preference order of DirectX 12 adapters: graphics cards first, then virtual ones, then the CPU (WARP).
fn adapter_rank(kind: wgpu::DeviceType) -> u8 {
    use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other, VirtualGpu};
    match kind {
        DiscreteGpu => 0,
        IntegratedGpu => 1,
        VirtualGpu => 2,
        Cpu => 3,
        Other => 4,
    }
}

fn adapter_selector(fail: bool) -> NativeAdapterSelectorMethod {
    Arc::new(move |adapters, surface| {
        if fail {
            return Err("simulated: no DirectX graphics adapter".to_string());
        }
        adapters
            .iter()
            .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
            .min_by_key(|a| adapter_rank(a.get_info().device_type))
            .cloned()
            .ok_or_else(|| "no graphics adapter can draw to this window".to_string())
    })
}

/// Window options for an `eframe` attempt (`None` for `Attempt::Software`, which runs directly on `softbuffer`).
pub fn native_options(viewport: egui::ViewportBuilder, centered: bool, attempt: Attempt) -> Option<eframe::NativeOptions> {
    let base = eframe::NativeOptions { viewport, centered, ..Default::default() };
    match attempt {
        // An impossible depth buffer: no OpenGL configuration matches, as on a machine without OpenGL.
        Attempt::OpenGl { fail } => Some(eframe::NativeOptions { renderer: eframe::Renderer::Glow, depth_buffer: if fail { 255 } else { 0 }, ..base }),
        Attempt::DirectX { fail } => Some(eframe::NativeOptions {
            renderer: eframe::Renderer::Wgpu,
            wgpu_options: WgpuConfiguration {
                wgpu_setup: WgpuSetup::CreateNew(WgpuSetupCreateNew { native_adapter_selector: Some(adapter_selector(fail)), ..WgpuSetupCreateNew::without_display_handle() }),
                ..Default::default()
            },
            ..base
        }),
        Attempt::Software => None,
    }
}

/// What DirectX picked, for the diagnostics.
pub fn adapter_text(info: &wgpu::AdapterInfo) -> String {
    format!("{:?} via wgpu | {} ({:?})", info.backend, info.name, info.device_type)
}

struct ErrorCaptureLogger;

static LAST_ERROR: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static LOGGER_INSTALLED: OnceLock<()> = OnceLock::new();

fn error_slot() -> &'static Mutex<Option<String>> {
    LAST_ERROR.get_or_init(|| Mutex::new(None))
}

impl log::Log for ErrorCaptureLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Error
    }

    fn log(&self, record: &log::Record<'_>) {
        if record.level() == log::Level::Error {
            let msg = record.args().to_string();
            let clean = msg.strip_prefix("Exiting because of error: ").unwrap_or(&msg).to_string();
            if let Ok(mut guard) = error_slot().lock() {
                *guard = Some(clean);
            }
        }
    }

    fn flush(&self) {}
}

/// Install a lightweight `log` sink so `eframe::create_native` failures logged via `log::error!`
/// are preserved for `crash.log` and the startup error dialog.
pub fn install_error_capture() {
    LOGGER_INSTALLED.get_or_init(|| {
        static LOGGER: ErrorCaptureLogger = ErrorCaptureLogger;
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(log::LevelFilter::Error);
        }
    });
}

pub fn clear_captured_error() {
    if let Ok(mut guard) = error_slot().lock() {
        *guard = None;
    }
}

pub fn take_captured_error() -> Option<String> {
    error_slot().lock().ok().and_then(|mut g| g.take())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other, VirtualGpu};

    #[test]
    fn the_choice_names_are_parsed() {
        assert_eq!(RendererChoice::parse("AUTO"), Some(RendererChoice::Auto));
        assert_eq!(RendererChoice::parse("opengl"), Some(RendererChoice::OpenGl));
        assert_eq!(RendererChoice::parse("directx"), Some(RendererChoice::DirectX));
        assert_eq!(RendererChoice::parse("software"), Some(RendererChoice::Software));
        assert_eq!(RendererChoice::parse("vulkan"), None);
    }

    #[test]
    fn auto_tries_opengl_then_directx_then_software() {
        assert_eq!(attempts(RendererChoice::Auto, false, false), vec![Attempt::OpenGl { fail: false }, Attempt::DirectX { fail: false }, Attempt::Software]);
        assert_eq!(attempts(RendererChoice::Auto, true, false), vec![Attempt::OpenGl { fail: true }, Attempt::DirectX { fail: false }, Attempt::Software]);
        assert_eq!(attempts(RendererChoice::Auto, false, true), vec![Attempt::OpenGl { fail: true }, Attempt::DirectX { fail: true }, Attempt::Software]);
        assert_eq!(attempts(RendererChoice::OpenGl, false, false), vec![Attempt::OpenGl { fail: false }]);
        assert_eq!(attempts(RendererChoice::DirectX, false, false), vec![Attempt::DirectX { fail: false }]);
        assert_eq!(attempts(RendererChoice::DirectX, false, true), vec![Attempt::DirectX { fail: true }]);
        assert_eq!(attempts(RendererChoice::Software, false, false), vec![Attempt::Software]);
        assert!(native_options(egui::ViewportBuilder::default(), false, Attempt::Software).is_none());
    }

    #[test]
    fn adapters_are_ranked_cards_first_and_the_cpu_last() {
        let mut kinds = [Other, Cpu, VirtualGpu, IntegratedGpu, DiscreteGpu];
        kinds.sort_by_key(|k| adapter_rank(*k));
        assert_eq!(kinds, [DiscreteGpu, IntegratedGpu, VirtualGpu, Cpu, Other]);
    }
}
