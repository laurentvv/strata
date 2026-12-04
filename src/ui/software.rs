//! Pure CPU software renderer and `winit` + `softbuffer` runner for `egui`.
//!
//! Used as the final fallback when neither OpenGL 2.0+ nor DirectX 12 is available (for example
//! Windows Server 2012 / 2012 R2, RDP sessions without a GPU driver, or bare virtual machines), or
//! when `--renderer software` is requested explicitly.

use eframe::egui::{self, Color32, TextureFilter, TextureId, TextureOptions, TextureWrapMode, ViewportEvent, ViewportId, ViewportInfo};
use eframe::UserEvent;
use egui_winit::ActionRequested;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;
use winit::window::{Window, WindowId};

/// Minimum interval between repaints for invisible or minimized windows (matches `eframe`).
const INVISIBLE_WINDOW_REPAINT_INTERVAL: Duration = Duration::from_millis(100);

/// Graphics description shown in diagnostics and crash reports.
pub fn graphics_text() -> String {
    if cfg!(windows) {
        "CPU software | softbuffer (GDI)".to_string()
    } else {
        "CPU software | softbuffer".to_string()
    }
}

/// Exact `(x + 127) / 255` for all `x` in `0..=65025` (used for 8-bit sRGBA multiply/blend).
#[inline]
const fn div_255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

/// Pack RGB into `softbuffer`'s `0x00RRGGBB` pixel format.
#[inline]
const fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
fn mul_color(a: Color32, b: Color32) -> Color32 {
    Color32::from_rgba_premultiplied(
        div_255(a.r() as u32 * b.r() as u32) as u8,
        div_255(a.g() as u32 * b.g() as u32) as u8,
        div_255(a.b() as u32 * b.b() as u32) as u8,
        div_255(a.a() as u32 * b.a() as u32) as u8,
    )
}

#[inline]
fn blend_pixel(dst: &mut u32, src: Color32) {
    let sa = src.a();
    if sa == 255 {
        *dst = pack_rgb(src.r(), src.g(), src.b());
        return;
    }
    let (sr, sg, sb) = (src.r(), src.g(), src.b());
    if sa == 0 && sr == 0 && sg == 0 && sb == 0 {
        return;
    }
    let d = *dst;
    let inv_a = 255 - sa as u32;
    let dr = (d >> 16) & 0xff;
    let dg = (d >> 8) & 0xff;
    let db = d & 0xff;
    let r = sr.saturating_add(div_255(dr * inv_a) as u8);
    let g = sg.saturating_add(div_255(dg * inv_a) as u8);
    let b = sb.saturating_add(div_255(db * inv_a) as u8);
    *dst = pack_rgb(r, g, b);
}

#[derive(Clone)]
struct SoftTexture {
    width: usize,
    height: usize,
    pixels: Vec<Color32>,
    options: TextureOptions,
}

impl SoftTexture {
    fn from_color_image(img: &egui::ColorImage, options: TextureOptions) -> Self {
        Self { width: img.width(), height: img.height(), pixels: img.pixels.clone(), options }
    }

    fn patch(&mut self, [px, py]: [usize; 2], img: &egui::ColorImage, options: TextureOptions) {
        self.options = options;
        let pw = img.width();
        let ph = img.height();
        if px >= self.width || py >= self.height {
            return;
        }
        let copy_w = pw.min(self.width - px);
        let copy_h = ph.min(self.height - py);
        for row in 0..copy_h {
            let src_start = row * pw;
            let dst_start = (py + row) * self.width + px;
            self.pixels[dst_start..dst_start + copy_w].copy_from_slice(&img.pixels[src_start..src_start + copy_w]);
        }
    }

    #[inline]
    fn wrap_coord(c: f32, mode: TextureWrapMode) -> f32 {
        match mode {
            TextureWrapMode::ClampToEdge => c.clamp(0.0, 1.0),
            TextureWrapMode::Repeat => c.rem_euclid(1.0),
            TextureWrapMode::MirroredRepeat => {
                let t = c.rem_euclid(2.0);
                if t > 1.0 { 2.0 - t } else { t }
            }
        }
    }

    #[inline]
    fn wrap_index(idx: isize, len: usize, mode: TextureWrapMode) -> usize {
        let len_i = len as isize;
        match mode {
            TextureWrapMode::ClampToEdge => idx.clamp(0, len_i - 1) as usize,
            TextureWrapMode::Repeat => idx.rem_euclid(len_i) as usize,
            TextureWrapMode::MirroredRepeat => {
                let period = len_i * 2;
                let m = idx.rem_euclid(period);
                if m >= len_i { (period - 1 - m) as usize } else { m as usize }
            }
        }
    }

    #[inline]
    fn sample(&self, u: f32, v: f32) -> Color32 {
        if self.width == 0 || self.height == 0 || self.pixels.is_empty() {
            return Color32::TRANSPARENT;
        }
        let mode = self.options.wrap_mode;
        let u = Self::wrap_coord(u, mode);
        let v = Self::wrap_coord(v, mode);
        // `egui` uses Linear for most textures; Nearest is fast-pathed when requested.
        match self.options.magnification {
            TextureFilter::Nearest if self.options.minification == TextureFilter::Nearest => {
                let x = ((u * self.width as f32).floor() as isize).clamp(0, self.width as isize - 1) as usize;
                let y = ((v * self.height as f32).floor() as isize).clamp(0, self.height as isize - 1) as usize;
                self.pixels[y * self.width + x]
            }
            _ => {
                let fx = u * self.width as f32 - 0.5;
                let fy = v * self.height as f32 - 0.5;
                let x0f = fx.floor();
                let y0f = fy.floor();
                let x0i = x0f as isize;
                let y0i = y0f as isize;
                let tx = (fx - x0f).clamp(0.0, 1.0);
                let ty = (fy - y0f).clamp(0.0, 1.0);
                let x0 = Self::wrap_index(x0i, self.width, mode);
                let x1 = Self::wrap_index(x0i + 1, self.width, mode);
                let y0 = Self::wrap_index(y0i, self.height, mode);
                let y1 = Self::wrap_index(y0i + 1, self.height, mode);

                let c00 = self.pixels[y0 * self.width + x0];
                let c10 = self.pixels[y0 * self.width + x1];
                let c01 = self.pixels[y1 * self.width + x0];
                let c11 = self.pixels[y1 * self.width + x1];

                let wx = (tx * 256.0 + 0.5) as u32;
                let wy = (ty * 256.0 + 0.5) as u32;
                let inv_wx = 256 - wx;
                let inv_wy = 256 - wy;

                let interp = |a: u8, b: u8, c: u8, d: u8| -> u8 {
                    let top = a as u32 * inv_wx + b as u32 * wx;
                    let bot = c as u32 * inv_wx + d as u32 * wx;
                    ((top * inv_wy + bot * wy + 32768) >> 16) as u8
                };

                Color32::from_rgba_premultiplied(
                    interp(c00.r(), c10.r(), c01.r(), c11.r()),
                    interp(c00.g(), c10.g(), c01.g(), c11.g()),
                    interp(c00.b(), c10.b(), c01.b(), c11.b()),
                    interp(c00.a(), c10.a(), c01.a(), c11.a()),
                )
            }
        }
    }
}

/// CPU rasterizer for `egui` primitives and textures.
#[derive(Default)]
pub struct SoftPainter {
    textures: HashMap<TextureId, SoftTexture>,
}

impl SoftPainter {
    pub fn update_textures(&mut self, delta: &mut egui::TexturesDelta) {
        for (id, image_deltas) in delta.set.drain() {
            for image_delta in image_deltas {
                let egui::ImageData::Color(img) = &image_delta.image;
                match image_delta.pos {
                    Some(pos) => {
                        if let Some(tex) = self.textures.get_mut(&id) {
                            tex.patch(pos, img, image_delta.options);
                        } else {
                            self.textures.insert(id, SoftTexture::from_color_image(img, image_delta.options));
                        }
                    }
                    None => {
                        self.textures.insert(id, SoftTexture::from_color_image(img, image_delta.options));
                    }
                }
            }
        }
    }

    pub fn free_textures(&mut self, delta: &mut egui::TexturesDelta) {
        for id in delta.free.drain() {
            self.textures.remove(&id);
        }
    }

    pub fn paint(&self, fb: &mut [u32], width: usize, height: usize, pixels_per_point: f32, clear: Color32, primitives: &[egui::ClippedPrimitive]) {
        if width == 0 || height == 0 || fb.len() < width * height {
            return;
        }
        fb[..width * height].fill(pack_rgb(clear.r(), clear.g(), clear.b()));

        for egui::ClippedPrimitive { clip_rect, primitive } in primitives {
            let cx0 = ((clip_rect.min.x * pixels_per_point).floor() as isize).clamp(0, width as isize) as usize;
            let cy0 = ((clip_rect.min.y * pixels_per_point).floor() as isize).clamp(0, height as isize) as usize;
            let cx1 = ((clip_rect.max.x * pixels_per_point).ceil() as isize).clamp(0, width as isize) as usize;
            let cy1 = ((clip_rect.max.y * pixels_per_point).ceil() as isize).clamp(0, height as isize) as usize;
            if cx0 >= cx1 || cy0 >= cy1 {
                continue;
            }
            if let egui::epaint::Primitive::Mesh(mesh) = primitive {
                self.paint_mesh(fb, width, pixels_per_point, [cx0, cy0, cx1, cy1], mesh);
            }
        }
    }

    fn paint_mesh(&self, fb: &mut [u32], width: usize, ppp: f32, clip: [usize; 4], mesh: &egui::Mesh) {
        let tex = self.textures.get(&mesh.texture_id);
        let idx = &mesh.indices;
        let verts = &mesh.vertices;
        let mut i = 0;
        while i + 2 < idx.len() {
            if i + 5 < idx.len() {
                let tri1 = [idx[i] as usize, idx[i + 1] as usize, idx[i + 2] as usize];
                let tri2 = [idx[i + 3] as usize, idx[i + 4] as usize, idx[i + 5] as usize];
                if tri1.iter().chain(tri2.iter()).all(|&vi| vi < verts.len()) {
                    if let Some(quad) = detect_axis_aligned_quad(verts, tri1, tri2, ppp) {
                        paint_quad(fb, width, clip, tex, &quad);
                        i += 6;
                        continue;
                    }
                }
            }
            let (i0, i1, i2) = (idx[i] as usize, idx[i + 1] as usize, idx[i + 2] as usize);
            if i0 < verts.len() && i1 < verts.len() && i2 < verts.len() {
                paint_triangle(fb, width, clip, tex, &verts[i0], &verts[i1], &verts[i2], ppp);
            }
            i += 3;
        }
    }
}

struct AxisAlignedQuad {
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
    u0: f32,
    u1: f32,
    v0: f32,
    v1: f32,
    color: Color32,
}

fn detect_axis_aligned_quad(verts: &[egui::epaint::Vertex], t1: [usize; 3], t2: [usize; 3], ppp: f32) -> Option<AxisAlignedQuad> {
    let all = [t1[0], t1[1], t1[2], t2[0], t2[1], t2[2]];
    let color = verts[all[0]].color;
    if all[1..].iter().any(|&vi| verts[vi].color != color) {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &vi in &all {
        let p = verts[vi].pos;
        min_x = min_x.min(p.x * ppp);
        max_x = max_x.max(p.x * ppp);
        min_y = min_y.min(p.y * ppp);
        max_y = max_y.max(p.y * ppp);
    }
    let w = max_x - min_x;
    let h = max_y - min_y;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    let area = |t: [usize; 3]| -> f32 {
        let a = verts[t[0]].pos;
        let b = verts[t[1]].pos;
        let c = verts[t[2]].pos;
        ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() * ppp * ppp * 0.5
    };
    let rect_area = w * h;
    if (area(t1) + area(t2) - rect_area).abs() > 0.05 * rect_area.max(1.0) {
        return None;
    }

    let eps = 1e-3;
    let mut u_left: Option<f32> = None;
    let mut u_right: Option<f32> = None;
    let mut v_top: Option<f32> = None;
    let mut v_bot: Option<f32> = None;

    for &vi in &all {
        let p = verts[vi].pos;
        let uv = verts[vi].uv;
        let x = p.x * ppp;
        let y = p.y * ppp;

        let on_left = (x - min_x).abs() <= eps;
        let on_right = (x - max_x).abs() <= eps;
        let on_top = (y - min_y).abs() <= eps;
        let on_bot = (y - max_y).abs() <= eps;
        if (!on_left && !on_right) || (!on_top && !on_bot) {
            return None;
        }
        if on_left {
            match u_left {
                Some(prev) if (prev - uv.x).abs() > 1e-5 => return None,
                None => u_left = Some(uv.x),
                _ => {}
            }
        }
        if on_right {
            match u_right {
                Some(prev) if (prev - uv.x).abs() > 1e-5 => return None,
                None => u_right = Some(uv.x),
                _ => {}
            }
        }
        if on_top {
            match v_top {
                Some(prev) if (prev - uv.y).abs() > 1e-5 => return None,
                None => v_top = Some(uv.y),
                _ => {}
            }
        }
        if on_bot {
            match v_bot {
                Some(prev) if (prev - uv.y).abs() > 1e-5 => return None,
                None => v_bot = Some(uv.y),
                _ => {}
            }
        }
    }

    Some(AxisAlignedQuad { min_x, max_x, min_y, max_y, u0: u_left?, u1: u_right?, v0: v_top?, v1: v_bot?, color })
}

fn paint_quad(fb: &mut [u32], width: usize, [cx0, cy0, cx1, cy1]: [usize; 4], tex: Option<&SoftTexture>, q: &AxisAlignedQuad) {
    let x0 = ((q.min_x - 0.5).ceil() as isize).max(cx0 as isize).min(cx1 as isize) as usize;
    let x1 = ((q.max_x - 0.5).ceil() as isize).max(cx0 as isize).min(cx1 as isize) as usize;
    let y0 = ((q.min_y - 0.5).ceil() as isize).max(cy0 as isize).min(cy1 as isize) as usize;
    let y1 = ((q.max_y - 0.5).ceil() as isize).max(cy0 as isize).min(cy1 as isize) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let const_uv = (q.u0 - q.u1).abs() < 1e-6 && (q.v0 - q.v1).abs() < 1e-6;
    if const_uv || tex.is_none() {
        let src = match tex {
            Some(t) => mul_color(q.color, t.sample(q.u0, q.v0)),
            None => q.color,
        };
        if src.a() == 255 {
            let packed = pack_rgb(src.r(), src.g(), src.b());
            for y in y0..y1 {
                let row = y * width;
                fb[row + x0..row + x1].fill(packed);
            }
        } else if src != Color32::TRANSPARENT {
            for y in y0..y1 {
                let row = y * width;
                for x in x0..x1 {
                    blend_pixel(&mut fb[row + x], src);
                }
            }
        }
        return;
    }

    let tex = tex.unwrap();
    let du_dx = (q.u1 - q.u0) / (q.max_x - q.min_x);
    let dv_dy = (q.v1 - q.v0) / (q.max_y - q.min_y);
    let white = q.color == Color32::WHITE;

    for y in y0..y1 {
        let v = q.v0 + (y as f32 + 0.5 - q.min_y) * dv_dy;
        let row = y * width;
        let mut u = q.u0 + (x0 as f32 + 0.5 - q.min_x) * du_dx;
        for x in x0..x1 {
            let t = tex.sample(u, v);
            let src = if white { t } else { mul_color(q.color, t) };
            blend_pixel(&mut fb[row + x], src);
            u += du_dx;
        }
    }
}

#[inline]
const fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

/// Top-left edge rule in screen space (+y down, `area2 > 0`).
#[inline]
const fn is_top_left(ax: f32, ay: f32, bx: f32, by: f32) -> bool {
    by < ay || (by == ay && bx > ax)
}

#[allow(clippy::too_many_arguments)]
fn paint_triangle(
    fb: &mut [u32],
    width: usize,
    [cx0, cy0, cx1, cy1]: [usize; 4],
    tex: Option<&SoftTexture>,
    v0_in: &egui::epaint::Vertex,
    v1_in: &egui::epaint::Vertex,
    v2_in: &egui::epaint::Vertex,
    ppp: f32,
) {
    let p0x = v0_in.pos.x * ppp;
    let p0y = v0_in.pos.y * ppp;
    let mut p1x = v1_in.pos.x * ppp;
    let mut p1y = v1_in.pos.y * ppp;
    let mut p2x = v2_in.pos.x * ppp;
    let mut p2y = v2_in.pos.y * ppp;

    let mut area2 = edge_fn(p0x, p0y, p1x, p1y, p2x, p2y);
    if area2.abs() < 1e-6 {
        return;
    }
    let (v0, mut v1, mut v2) = (v0_in, v1_in, v2_in);
    if area2 < 0.0 {
        std::mem::swap(&mut p1x, &mut p2x);
        std::mem::swap(&mut p1y, &mut p2y);
        std::mem::swap(&mut v1, &mut v2);
        area2 = -area2;
    }

    let min_x = p0x.min(p1x).min(p2x);
    let max_x = p0x.max(p1x).max(p2x);
    let min_y = p0y.min(p1y).min(p2y);
    let max_y = p0y.max(p1y).max(p2y);

    let x0 = ((min_x - 0.5).floor() as isize).max(cx0 as isize).min(cx1 as isize) as usize;
    let x1 = ((max_x - 0.5).ceil() as isize + 1).max(cx0 as isize).min(cx1 as isize) as usize;
    let y0 = ((min_y - 0.5).floor() as isize).max(cy0 as isize).min(cy1 as isize) as usize;
    let y1 = ((max_y - 0.5).ceil() as isize + 1).max(cy0 as isize).min(cy1 as isize) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let inv_area = 1.0 / area2;
    let tl0 = is_top_left(p1x, p1y, p2x, p2y);
    let tl1 = is_top_left(p2x, p2y, p0x, p0y);
    let tl2 = is_top_left(p0x, p0y, p1x, p1y);

    let const_color = v0.color == v1.color && v1.color == v2.color;
    let const_uv = (v0.uv.x - v1.uv.x).abs() < 1e-6 && (v0.uv.x - v2.uv.x).abs() < 1e-6 && (v0.uv.y - v1.uv.y).abs() < 1e-6 && (v0.uv.y - v2.uv.y).abs() < 1e-6;

    // Edge equation step increments for +1 in x and +1 in y.
    let dx0 = -(p2y - p1y);
    let dy0 = p2x - p1x;
    let dx1 = -(p0y - p2y);
    let dy1 = p0x - p2x;
    let dx2 = -(p1y - p0y);
    let dy2 = p1x - p0x;

    let start_x = x0 as f32 + 0.5;
    let start_y = y0 as f32 + 0.5;
    let mut e0_row = edge_fn(p1x, p1y, p2x, p2y, start_x, start_y);
    let mut e1_row = edge_fn(p2x, p2y, p0x, p0y, start_x, start_y);
    let mut e2_row = edge_fn(p0x, p0y, p1x, p1y, start_x, start_y);

    let const_tex = if const_uv { Some(tex.map_or(Color32::WHITE, |t| t.sample(v0.uv.x, v0.uv.y))) } else { None };
    let const_src = if const_color && const_uv {
        Some(match const_tex {
            Some(t) if v0.color == Color32::WHITE => t,
            Some(t) => mul_color(v0.color, t),
            None => v0.color,
        })
    } else {
        None
    };

    for y in y0..y1 {
        let mut e0 = e0_row;
        let mut e1 = e1_row;
        let mut e2 = e2_row;
        let row = y * width;

        for x in x0..x1 {
            let in0 = if tl0 { e0 >= 0.0 } else { e0 > 0.0 };
            let in1 = if tl1 { e1 >= 0.0 } else { e1 > 0.0 };
            let in2 = if tl2 { e2 >= 0.0 } else { e2 > 0.0 };
            if in0 && in1 && in2 {
                if let Some(src) = const_src {
                    blend_pixel(&mut fb[row + x], src);
                } else {
                    let w0 = (e0 * inv_area).clamp(0.0, 1.0);
                    let w1 = (e1 * inv_area).clamp(0.0, 1.0);
                    let w2 = (1.0 - w0 - w1).max(0.0);

                    let vc = if const_color {
                        v0.color
                    } else {
                        Color32::from_rgba_premultiplied(
                            (w0 * v0.color.r() as f32 + w1 * v1.color.r() as f32 + w2 * v2.color.r() as f32).round().clamp(0.0, 255.0) as u8,
                            (w0 * v0.color.g() as f32 + w1 * v1.color.g() as f32 + w2 * v2.color.g() as f32).round().clamp(0.0, 255.0) as u8,
                            (w0 * v0.color.b() as f32 + w1 * v1.color.b() as f32 + w2 * v2.color.b() as f32).round().clamp(0.0, 255.0) as u8,
                            (w0 * v0.color.a() as f32 + w1 * v1.color.a() as f32 + w2 * v2.color.a() as f32).round().clamp(0.0, 255.0) as u8,
                        )
                    };

                    let tc = match (const_tex, tex) {
                        (Some(t), _) => t,
                        (None, Some(t)) => {
                            let u = w0 * v0.uv.x + w1 * v1.uv.x + w2 * v2.uv.x;
                            let v = w0 * v0.uv.y + w1 * v1.uv.y + w2 * v2.uv.y;
                            t.sample(u, v)
                        }
                        (None, None) => Color32::WHITE,
                    };

                    let src = if vc == Color32::WHITE { tc } else if tc == Color32::WHITE { vc } else { mul_color(vc, tc) };
                    blend_pixel(&mut fb[row + x], src);
                }
            }
            e0 += dx0;
            e1 += dx1;
            e2 += dx2;
        }
        e0_row += dy0;
        e1_row += dy1;
        e2_row += dy2;
    }
}

fn center_viewport_if_needed(viewport: egui::ViewportBuilder, centered: bool, event_loop: &ActiveEventLoop) -> egui::ViewportBuilder {
    if !centered || viewport.position.is_some() {
        return viewport;
    }
    let Some(monitor) = event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next()) else {
        return viewport;
    };
    let monitor_size = monitor.size().to_logical::<f32>(monitor.scale_factor());
    let inner = viewport.inner_size.unwrap_or(egui::vec2(1200.0, 800.0));
    if monitor_size.width > 0.0 && monitor_size.height > 0.0 {
        let x = ((monitor_size.width - inner.x) * 0.5).max(0.0);
        let y = ((monitor_size.height - inner.y) * 0.5).max(0.0);
        return viewport.with_position([x, y]);
    }
    viewport
}

fn is_invisible_or_minimized(window: &Window) -> bool {
    window.is_visible() == Some(false) || window.is_minimized() == Some(true)
}

fn framebuffer_to_color_image(fb: &[u32], width: usize, height: usize) -> egui::ColorImage {
    let pixels = fb[..width * height]
        .iter()
        .map(|&p| Color32::from_rgb(((p >> 16) & 0xff) as u8, ((p >> 8) & 0xff) as u8, (p & 0xff) as u8))
        .collect();
    egui::ColorImage::new([width, height], pixels)
}

struct SoftwareRunner<F> {
    viewport: egui::ViewportBuilder,
    centered: bool,
    build_app: Option<F>,
    egui_ctx: egui::Context,
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    window: Option<Arc<Window>>,
    egui_state: Option<egui_winit::State>,
    _sb_context: Option<softbuffer::Context<Arc<Window>>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
    painter: SoftPainter,
    app: Option<super::app::App>,
    viewport_info: ViewportInfo,
    actions_requested: Vec<ActionRequested>,
    next_repaint: Option<Instant>,
    is_first_frame: bool,
    surface_size: (u32, u32),
    error: Option<String>,
}

impl<F: FnOnce(&egui::Context) -> super::app::App> SoftwareRunner<F> {
    fn new(viewport: egui::ViewportBuilder, centered: bool, build_app: F, proxy: winit::event_loop::EventLoopProxy<UserEvent>) -> Self {
        let egui_ctx = egui::Context::default();
        egui_ctx.set_embed_viewports(false);
        egui_ctx.options_mut(|o| {
            o.max_passes = 2.try_into().expect("2 is non-zero");
        });
        let p = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |info| {
            let when = Instant::now() + info.delay;
            let _ = p.send_event(UserEvent::RequestRepaint { viewport_id: info.viewport_id, when, cumulative_pass_nr: info.current_cumulative_pass_nr });
        });
        Self {
            viewport,
            centered,
            build_app: Some(build_app),
            egui_ctx,
            proxy,
            window: None,
            egui_state: None,
            _sb_context: None,
            surface: None,
            painter: SoftPainter::default(),
            app: None,
            viewport_info: ViewportInfo::default(),
            actions_requested: Vec::new(),
            next_repaint: None,
            is_first_frame: true,
            surface_size: (0, 0),
            error: None,
        }
    }

    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        if self.window.is_some() {
            return Ok(());
        }
        let vp = center_viewport_if_needed(self.viewport.clone(), self.centered, event_loop);
        let window = Arc::new(egui_winit::create_window(&self.egui_ctx, event_loop, &vp).map_err(|e| format!("failed to create window: {e}"))?);
        let state = egui_winit::State::new(self.egui_ctx.clone(), ViewportId::ROOT, window.as_ref(), Some(window.scale_factor() as f32), window.theme(), Some(4096));
        let sb_ctx = softbuffer::Context::new(Arc::clone(&window)).map_err(|e| format!("softbuffer context error: {e}"))?;
        let surface = softbuffer::Surface::new(&sb_ctx, Arc::clone(&window)).map_err(|e| format!("softbuffer surface error: {e}"))?;

        crate::diag::set_gui_running();
        crate::diag::set_graphics(graphics_text());

        let build = self.build_app.take().ok_or_else(|| "software app builder already consumed".to_string())?;
        let app = build(&self.egui_ctx);

        self.window = Some(window);
        self.egui_state = Some(state);
        self._sb_context = Some(sb_ctx);
        self.surface = Some(surface);
        self.app = Some(app);
        self.schedule_repaint(Instant::now());
        Ok(())
    }

    fn schedule_repaint(&mut self, when: Instant) {
        self.next_repaint = Some(self.next_repaint.map_or(when, |cur| cur.min(when)));
    }

    fn paint_frame(&mut self, event_loop: &ActiveEventLoop) {
        let mut repaint_at: Option<Instant> = None;
        let mut close_requested = false;
        let mut frame_error: Option<String> = None;

        if let (Some(window), Some(egui_state), Some(surface), Some(app)) =
            (self.window.as_ref(), self.egui_state.as_mut(), self.surface.as_mut(), self.app.as_mut())
        {
            let size = window.inner_size();
            if size.width == 0 || size.height == 0 {
                // Minimized window on Windows reports 0x0: sleep instead of busy-looping.
                self.schedule_repaint(Instant::now() + INVISIBLE_WINDOW_REPAINT_INTERVAL);
                return;
            }

            let is_init = self.is_first_frame;
            self.is_first_frame = false;
            egui_winit::update_viewport_info(&mut self.viewport_info, &self.egui_ctx, window, is_init);

            let mut raw_input = egui_state.take_egui_input(window);
            raw_input.viewports.insert(ViewportId::ROOT, self.viewport_info.clone());
            self.viewport_info.events.clear();

            let full_output = self.egui_ctx.run_ui(raw_input, |ui| app.draw(ui));
            let clear = self.egui_ctx.global_style().visuals.window_fill;

            let egui::FullOutput { platform_output, mut textures_delta, shapes, pixels_per_point, viewport_output } = full_output;

            egui_state.handle_platform_output_with_event_loop(window, event_loop, platform_output);

            if let Some(root_out) = viewport_output.get(&ViewportId::ROOT) {
                if let Some(when) = Instant::now().checked_add(root_out.repaint_delay) {
                    repaint_at = Some(when);
                }
                egui_winit::process_viewport_commands(&self.egui_ctx, &mut self.viewport_info, root_out.commands.iter().cloned(), window, &mut self.actions_requested);
                if self.viewport_info.events.contains(&ViewportEvent::Close) {
                    close_requested = true;
                }
            }

            let clipped_primitives = self.egui_ctx.tessellate(shapes, pixels_per_point);
            self.painter.update_textures(&mut textures_delta);

            if let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) {
                if self.surface_size != (size.width, size.height) {
                    if let Err(e) = surface.resize(nw, nh) {
                        frame_error = Some(format!("softbuffer resize error: {e}"));
                    } else {
                        self.surface_size = (size.width, size.height);
                    }
                }

                if frame_error.is_none() {
                    match surface.buffer_mut() {
                        Ok(mut buffer) => {
                            self.painter.paint(&mut buffer, size.width as usize, size.height as usize, pixels_per_point, clear, &clipped_primitives);

                            for action in self.actions_requested.drain(..) {
                                match action {
                                    ActionRequested::Screenshot(user_data) => {
                                        let image = framebuffer_to_color_image(&buffer, size.width as usize, size.height as usize);
                                        egui_state.egui_input_mut().events.push(egui::Event::Screenshot {
                                            viewport_id: ViewportId::ROOT,
                                            user_data,
                                            image: Arc::new(image),
                                        });
                                        repaint_at = Some(Instant::now());
                                    }
                                    ActionRequested::Cut => egui_state.egui_input_mut().events.push(egui::Event::Cut),
                                    ActionRequested::Copy => egui_state.egui_input_mut().events.push(egui::Event::Copy),
                                    ActionRequested::Paste => {
                                        if let Some(contents) = egui_state.clipboard_text() {
                                            let contents = contents.replace("\r\n", "\n");
                                            if !contents.is_empty() {
                                                egui_state.egui_input_mut().events.push(egui::Event::Paste(contents));
                                            }
                                        }
                                    }
                                }
                            }

                            if let Err(e) = buffer.present() {
                                frame_error = Some(format!("softbuffer present error: {e}"));
                            }
                        }
                        Err(e) => {
                            frame_error = Some(format!("softbuffer buffer error: {e}"));
                        }
                    }
                }
            }

            self.painter.free_textures(&mut textures_delta);
        }

        if let Some(err) = frame_error {
            self.error = Some(err);
            event_loop.exit();
            return;
        }
        if let Some(when) = repaint_at {
            self.schedule_repaint(when);
        }
        if close_requested {
            event_loop.exit();
        }
    }

    fn process_repaints(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if let Some(when) = self.next_repaint {
            if now >= when {
                self.next_repaint = None;
                if let Some(window) = self.window.as_ref() {
                    if is_invisible_or_minimized(window) {
                        self.paint_frame(event_loop);
                        self.schedule_repaint(Instant::now() + INVISIBLE_WINDOW_REPAINT_INTERVAL);
                    } else {
                        window.request_redraw();
                    }
                }
            }
        }
        event_loop.set_control_flow(match self.next_repaint {
            Some(when) => ControlFlow::WaitUntil(when),
            None => ControlFlow::Wait,
        });
    }
}

impl<F: FnOnce(&egui::Context) -> super::app::App> ApplicationHandler<UserEvent> for SoftwareRunner<F> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Err(e) = self.init(event_loop) {
            self.error = Some(e);
            event_loop.exit();
            return;
        }
        self.process_repaints(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, _cause: StartCause) {
        if self.window.is_some() {
            self.process_repaints(event_loop);
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::RequestRepaint { when, cumulative_pass_nr, viewport_id } => {
                let current_pass_nr = self.egui_ctx.cumulative_pass_nr_for(viewport_id);
                if current_pass_nr == cumulative_pass_nr || current_pass_nr == cumulative_pass_nr + 1 {
                    let when = if self.window.as_deref().is_some_and(is_invisible_or_minimized) {
                        when.max(Instant::now() + INVISIBLE_WINDOW_REPAINT_INTERVAL)
                    } else {
                        when
                    };
                    self.schedule_repaint(when);
                }
            }
            UserEvent::AccessKitActionRequest(_) => {}
        }
        self.process_repaints(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _window_id: WindowId, event: WindowEvent) {
        match &event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                self.paint_frame(event_loop);
                self.process_repaints(event_loop);
                return;
            }
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                self.schedule_repaint(Instant::now());
            }
            _ => {}
        }

        let repaint = if let (Some(window), Some(egui_state)) = (self.window.as_ref(), self.egui_state.as_mut()) {
            let resp = egui_state.on_window_event(window, &event);
            let _ = &self.proxy;
            resp.repaint
        } else {
            false
        };
        if repaint {
            self.schedule_repaint(Instant::now());
        }
        self.process_repaints(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            self.process_repaints(event_loop);
        }
    }
}

/// Run `egui` + `softbuffer` on an existing `winit` event loop.
pub fn run_on_event_loop<F>(event_loop: &mut EventLoop<UserEvent>, viewport: egui::ViewportBuilder, centered: bool, build_app: F) -> Result<(), String>
where
    F: FnOnce(&egui::Context) -> super::app::App,
{
    let mut runner = SoftwareRunner::new(viewport, centered, build_app, event_loop.create_proxy());
    event_loop.run_app_on_demand(&mut runner).map_err(|e| format!("software event loop error: {e}"))?;
    if let Some(err) = runner.error {
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::epaint::{ClippedPrimitive, ImageDelta, Mesh, Primitive, Vertex};
    use eframe::egui::{pos2, vec2, Rect, TexturesDelta};

    fn clipped_mesh(clip: Rect, mesh: Mesh) -> ClippedPrimitive {
        ClippedPrimitive { clip_rect: clip, primitive: Primitive::Mesh(mesh) }
    }

    #[test]
    fn div_255_is_exact_over_full_byte_product_range() {
        for a in 0u32..=255 {
            for b in 0u32..=255 {
                let p = a * b;
                assert_eq!(div_255(p), (p + 127) / 255, "a={a} b={b}");
            }
        }
    }

    #[test]
    fn solid_rect_fills_inside_clip_rect_only() {
        let painter = SoftPainter::default();
        let mut mesh = Mesh::default();
        mesh.add_colored_rect(Rect::from_min_max(pos2(2.0, 2.0), pos2(8.0, 8.0)), Color32::from_rgb(200, 100, 50));
        let mut fb = vec![0u32; 10 * 10];
        let clear = Color32::from_rgb(10, 20, 30);
        painter.paint(&mut fb, 10, 10, 1.0, clear, &[clipped_mesh(Rect::from_min_max(pos2(3.0, 4.0), pos2(6.0, 7.0)), mesh)]);

        let bg = pack_rgb(10, 20, 30);
        let fg = pack_rgb(200, 100, 50);
        for y in 0..10 {
            for x in 0..10 {
                let expected = if (3..6).contains(&x) && (4..7).contains(&y) { fg } else { bg };
                assert_eq!(fb[y * 10 + x], expected, "at ({x}, {y})");
            }
        }
    }

    #[test]
    fn premultiplied_alpha_blending_composites_over_background() {
        let painter = SoftPainter::default();
        let mut mesh = Mesh::default();
        // 50%-ish premultiplied red: (128, 0, 0, 128) over (0, 100, 200).
        let src = Color32::from_rgba_premultiplied(128, 0, 0, 128);
        mesh.add_colored_rect(Rect::from_min_max(pos2(1.0, 1.0), pos2(3.0, 3.0)), src);
        let mut fb = vec![0u32; 4 * 4];
        painter.paint(&mut fb, 4, 4, 1.0, Color32::from_rgb(0, 100, 200), &[clipped_mesh(Rect::from_min_size(pos2(0.0, 0.0), vec2(4.0, 4.0)), mesh)]);
        let inv = 255 - 128u32;
        let expected = pack_rgb(128, div_255(100 * inv) as u8, div_255(200 * inv) as u8);
        assert_eq!(fb[4 + 1], expected);
        assert_eq!(fb[0], pack_rgb(0, 100, 200));
    }

    #[test]
    fn textured_quad_and_partial_atlas_patch_render_accurately() {
        let mut painter = SoftPainter::default();
        let id = TextureId::Managed(1);
        let initial = egui::ColorImage::filled([4, 4], Color32::from_rgb(10, 20, 30));
        let mut d1 = TexturesDelta::default();
        d1.set.entry(id).or_default().push(ImageDelta::full(initial, TextureOptions::NEAREST));
        painter.update_textures(&mut d1);

        let patch = egui::ColorImage::filled([2, 2], Color32::from_rgb(240, 180, 60));
        let mut d2 = TexturesDelta::default();
        d2.set.entry(id).or_default().push(ImageDelta::partial([2, 2], patch, TextureOptions::NEAREST));
        painter.update_textures(&mut d2);

        let mut mesh = Mesh::with_texture(id);
        mesh.add_rect_with_uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(4.0, 4.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let mut fb = vec![0u32; 4 * 4];
        painter.paint(&mut fb, 4, 4, 1.0, Color32::BLACK, &[clipped_mesh(Rect::from_min_size(pos2(0.0, 0.0), vec2(4.0, 4.0)), mesh)]);

        assert_eq!(fb[0], pack_rgb(10, 20, 30));
        assert_eq!(fb[3 * 4 + 3], pack_rgb(240, 180, 60));

        let mut free = TexturesDelta::default();
        free.free.insert(id);
        painter.free_textures(&mut free);
        assert!(painter.textures.is_empty());
    }

    #[test]
    fn adjacent_triangles_on_shared_diagonal_have_no_gaps_or_double_blends() {
        // Semi-transparent white (alpha=128) over black: any gap leaves 0, any double-blend exceeds 128!
        let semi = Color32::from_rgba_premultiplied(128, 128, 128, 128);
        let mesh = Mesh {
            vertices: vec![
                Vertex { pos: pos2(0.0, 0.0), uv: pos2(0.0, 0.0), color: semi },
                Vertex { pos: pos2(8.0, 0.0), uv: pos2(0.0, 0.0), color: semi },
                Vertex { pos: pos2(8.0, 8.0), uv: pos2(0.0, 0.0), color: semi },
                Vertex { pos: pos2(0.0, 8.0), uv: pos2(0.0, 0.0), color: semi },
            ],
            ..Default::default()
        };
        // Test non-rect-aligned general triangle path by perturbing one corner slightly off axis-aligned,
        // or calling paint_triangle directly on a shared diagonal!
        let mut fb = vec![0u32; 8 * 8];
        let clip = [0, 0, 8, 8];
        // CW/CCW mix: (0,0)-(8,0)-(8,8) and (0,0)-(8,8)-(0,8)
        paint_triangle(&mut fb, 8, clip, None, &mesh.vertices[0], &mesh.vertices[1], &mesh.vertices[2], 1.0);
        paint_triangle(&mut fb, 8, clip, None, &mesh.vertices[0], &mesh.vertices[2], &mesh.vertices[3], 1.0);
        let expected = pack_rgb(128, 128, 128);
        for y in 0..8 {
            for x in 0..8 {
                assert_eq!(fb[y * 8 + x], expected, "pixel ({x}, {y}) had gap or double-blend");
            }
        }

        // Also test opposite winding!
        let mut fb2 = vec![0u32; 8 * 8];
        paint_triangle(&mut fb2, 8, clip, None, &mesh.vertices[2], &mesh.vertices[1], &mesh.vertices[0], 1.0);
        paint_triangle(&mut fb2, 8, clip, None, &mesh.vertices[3], &mesh.vertices[2], &mesh.vertices[0], 1.0);
        assert_eq!(fb2, fb);
    }

    #[test]
    fn gradient_mesh_interpolates_vertex_colors() {
        let painter = SoftPainter::default();
        let mesh = Mesh {
            vertices: vec![
                Vertex { pos: pos2(0.0, 0.0), uv: pos2(0.0, 0.0), color: Color32::from_rgb(0, 0, 255) },
                Vertex { pos: pos2(10.0, 0.0), uv: pos2(0.0, 0.0), color: Color32::from_rgb(255, 0, 0) },
                Vertex { pos: pos2(10.0, 4.0), uv: pos2(0.0, 0.0), color: Color32::from_rgb(255, 0, 0) },
                Vertex { pos: pos2(0.0, 4.0), uv: pos2(0.0, 0.0), color: Color32::from_rgb(0, 0, 255) },
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Default::default()
        };
        let mut fb = vec![0u32; 10 * 4];
        painter.paint(&mut fb, 10, 4, 1.0, Color32::BLACK, &[clipped_mesh(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 4.0)), mesh)]);
        let left = fb[10];
        let right = fb[10 + 9];
        assert!((left & 0xff) > ((left >> 16) & 0xff), "left is mostly blue");
        assert!(((right >> 16) & 0xff) > (right & 0xff), "right is mostly red");
    }
}
