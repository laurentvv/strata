# Strata 0.2.0

Feature release of Strata, a fast disk space analyzer for Windows written in Rust. This release adds a **Deleted files** view that lists what an NTFS drive still holds of the files deleted from it and copies them to another drive, hardens the NTFS fast scan, and publishes a privacy policy.

## What's new in 0.2.0

- **Deleted files (new view, administrator, whole NTFS drive)**: Strata reads the Master File Table of a drive and lists the files that were deleted for good and that the file system still describes, with their path, size and date, and whether their data is still free, partly reused by other files, or gone. Tick the files to keep and copy them to a folder on another drive: Strata never writes to the drive it reads, never restores a file in place, gives a recovered file the date it had, and never overwrites an existing file. Each copy is reported (copied, all zeros, record reused in the meantime, failed). Files whose data was compressed or sparse, that were emptied, or whose record was reused by another file are left out. On a solid-state drive Windows has deleted data erased within seconds (TRIM): stop using the drive at once, and expect zeros. The path of a file is rebuilt from the records of its folders, with a leading ellipsis where they have been reused since. At most 200,000 deleted files are listed.
- **Command line**: `strata --cli D:\ --deleted` lists them, `--recover E:\restored` copies them all to `E:\restored` (another drive), `--json` gives a machine-readable report; a destination on the drive being read is refused with exit code 4.
- **NTFS fast scan hardened**: 4K-native drives (4096-byte sectors with 1 KB records) are read like the others; a volume whose geometry does not add up is refused before anything is read; the refusal is written in full in a banner above the tree; `tools/validate_mft.ps1` compares the fast scan with the regular one on a real drive.
- **Interface**: "1 item selected" when a single item is selected; French captions shortened where the ribbon ran out of room.
- **Privacy policy** ([PRIVACY.md](https://github.com/laurentvv/strata/blob/main/PRIVACY.md)) and installation from the Windows Package Manager documented in the README.

## Download

| File | What it is |
|---|---|
| `strata-v0.2.0-windows-x64.exe` | Standalone `strata.exe`: download and run directly without unpacking. |
| `strata-v0.2.0-windows-x64.zip` | Portable archive with `strata.exe`, `README.md`, `LICENSE`, and `strata.portable.example` (rename to `strata.portable` to store settings and scan history beside the program). |
| `strata-v0.2.0-windows-x64.msi` | Per-user installer: no administrator rights, installs in `%LOCALAPPDATA%\Programs\Strata`, Start menu shortcut, clean uninstall. |
| `*.sha256` | SHA-256 of each file. |

To check a download in PowerShell (prints `True` when it matches):

```powershell
(Get-FileHash .\strata-v0.2.0-windows-x64.msi -Algorithm SHA256).Hash.ToLower() -eq (Get-Content .\strata-v0.2.0-windows-x64.msi.sha256).Split(' ')[0]
```

**The program is not code-signed yet**, so Windows SmartScreen may show "unknown publisher" the first time you run it or the installer. It is compiled with the static C runtime (`+crt-static`) and path remapping so no Visual C++ Redistributable or build-machine paths are embedded.

## Reporting a problem

Open an issue at <https://github.com/laurentvv/strata/issues>. In the app, **Help > About > Copy diagnostics** gives the version, Windows build and graphics driver to paste; if Strata crashed or did not start, `crash.log` in `%APPDATA%\strata` (or `strata-data` next to a portable `strata.exe`) helps. Please read it first and keep anything private out of the report.

MIT license.
