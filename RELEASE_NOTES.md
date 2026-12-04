# Strata 0.1.1

Update release of Strata, a fast disk space analyzer for Windows written in Rust. This release adds a pure CPU software renderer fallback for Windows Server 2012 / 2012 R2, RDP sessions, and GPU-less VMs, along with security, stability, performance, and CLI improvements.

## What's new in 0.1.1

- **Pure CPU software renderer fallback**: when neither OpenGL 2.0+ nor DirectX 12 is available (for example Windows Server 2012 / 2012 R2, Remote Desktop sessions, or virtual machines without a GPU driver), Strata automatically falls back to a CPU rasterizer (`winit` + `egui-winit` + `softbuffer` over GDI). `--renderer auto|opengl|directx|software` forces a mode and `--simulate-no-gpu` tests the 3-stage fallback.
- **Security & deletion safety**: hardened `is_protected` against path traversal, forward slashes, and verbatim `\\?\` paths; safe handling of Windows junctions during deletion; detached subtrees excluded from old-file and age-bucket views.
- **Performance & UI**: lock-free `tr()` translation lookups, cached treemap layout and hard-link deduplicated `unique_alloc` stats, modern clean-up rules with per-row ignore, and collapsible HTML5 `<details>` trees in HTML exports.
- **CLI & stability**: `--json` output and `--fail-over SIZE` exit code 3 in headless `--cli` mode; MFT boot-sector shift and sparse allocation fixes; atomic settings saves and empty-tree export/snapshot safety.

## Download

| File | What it is |
|---|---|
| `strata-v0.1.1-windows-x64.exe` | Standalone `strata.exe`: download and run directly without unpacking. |
| `strata-v0.1.1-windows-x64.zip` | Portable archive with `strata.exe`, `README.md`, `LICENSE`, and `strata.portable.example` (rename to `strata.portable` to store settings and scan history beside the program). |
| `strata-v0.1.1-windows-x64.msi` | Per-user installer: no administrator rights, installs in `%LOCALAPPDATA%\Programs\Strata`, Start menu shortcut, clean uninstall. |
| `*.sha256` | SHA-256 of each file. |

To check a download in PowerShell (prints `True` when it matches):

```powershell
(Get-FileHash .\strata-v0.1.1-windows-x64.msi -Algorithm SHA256).Hash.ToLower() -eq (Get-Content .\strata-v0.1.1-windows-x64.msi.sha256).Split(' ')[0]
```

**The program is not code-signed yet**, so Windows SmartScreen may show "unknown publisher" the first time you run it or the installer. It is compiled with the static C runtime (`+crt-static`) and path remapping so no Visual C++ Redistributable or build-machine paths are embedded.

## Reporting a problem

Open an issue at <https://github.com/laurentvv/strata/issues>. In the app, **Help > About > Copy diagnostics** gives the version, Windows build and graphics driver to paste; if Strata crashed or did not start, `crash.log` in `%APPDATA%\strata` (or `strata-data` next to a portable `strata.exe`) helps. Please read it first and keep anything private out of the report.

MIT license.
