# Strata

A fast disk space analyzer for Windows, written in Rust. Scan a drive, see where the space went in a
live tree and a proportional map, find what can be cleaned, and keep a history to see what grew.

![Strata scanning C:\Windows](docs/screenshots/tree.png)

## Highlights

- **Live scan**: the tree and the map fill in while the drive is read (about 12 s for a 3.75 M-file
  drive on a fast SSD, 3 to 8 s for `C:\Windows` depending on the cache). Stop keeps what was found.
- **Start page**: one card per drive with its free space, common folders (your user folder, Downloads, Desktop,
  Documents, local app data, all users, temporary files) and the recent folders: one click starts a scan. A drive
  plugged in or unplugged appears or leaves by itself.
- **Proportional map** docked under (or beside) the tree, 5 nesting levels, individual files,
  free-space tile, follows the selection. Files are coloured by type (documents, images, video, audio,
  archives, code, executables; a block of mixed files is cut into proportional strips), with details
  on hover. Switch to colours by folder level in the View tab.
- **Scan history**: every finished scan is stored; the Changes view ranks what grew or vanished since
  any earlier scan, with a size-over-time chart.
- **Clean-up**: reclaimable folders, each marked *Safe* (regenerated automatically) or *Check first*:
  build output and dependency folders of your projects (`node_modules` with a lock file, Cargo `target`,
  .NET `bin`/`obj`, `__pycache__`, Zig, Unity `Library`, Unreal `Intermediate`, ...), browser caches (Chrome, Edge,
  Firefox, Brave), `AppData\Local\Temp`, crash dumps, package-manager caches (pip, uv, npm, pnpm, Yarn, Cargo, Go,
  NuGet, Maven), `Windows.old`, Docker WSL data; plus empty folders, duplicate files (keep one copy; hard links are
  not copies) and size by file age and big files not modified for over a year (always "Check first"). Right-click any
  row to ignore it in Clean-up permanently (reversible). Dependency folders of installed programs and globally
  installed tools are never offered. For what Strata does not delete itself (Windows Update files, system logs) there
  are buttons for Windows Disk Cleanup and the storage settings.
- **Safe by default**: deletions go to the Recycle Bin after a confirmation; a banner then says the space is only
  freed once it is emptied and offers to empty it (after asking: it empties the whole bin, and shows its size).
  "Delete permanently" is an unticked option of the confirmation; drive roots, the Windows and program folders and
  the profile folders themselves are always refused. Deletions run in the background with progress and a Stop button.
- **System space**: the Windows files that are easy to overlook (hibernation and paging files, restore points,
  the Recycle Bin, the component store `WinSxS`, update downloads, `Windows.old`...) with their size, what they are
  and how to reduce them, using Microsoft's own commands that you copy and run as administrator. Strata deletes
  nothing there. For a whole drive it also shows the gap between what the drive reports and what was found.
- **Deleted files** (administrator, whole NTFS drive): what the file system still describes of the files deleted
  for good, with their path, size and date, and whether their data is still there, partly reused by other files or
  gone. Tick the ones to keep and copy them to a folder on **another** drive: Strata never writes to the drive it
  reads, never restores a file in place and never overwrites an existing file; each copy is reported (copied, all
  zeros, record reused in the meantime, failed). On a solid-state drive Windows has the deleted data erased within
  seconds (TRIM): stop using the drive at once, and expect zeros.
- **Explorer-like actions**: right-click menu on every row (open, terminal, rename, new folder,
  rescan one folder, copy path, properties), Ctrl/Shift multi-selection, keyboard navigation,
  drag a folder onto the window to scan it.
- **Honest about what it cannot read**: without administrator rights, the start page explains what may be
  missing, and after a scan a banner counts the folders refused ("access denied"), lists them, and for a whole
  drive compares what the drive reports as used with what was found. One click restarts Strata as
  administrator (or always, in Options); the reminder can be turned off.
- **Opens without OpenGL or a GPU**: when a machine has no usable OpenGL (some virtual machines, remote
  sessions), Strata tries DirectX 12 and then falls back to a pure CPU software renderer (`softbuffer` over GDI),
  so the window still opens on Windows Server 2012 / 2012 R2, over RDP, in VMs, and on machines with no GPU
  driver at all.
- **Command line** for scripts and scheduled tasks: `strata --cli PATH --export report.csv|json|html --changes --cleanup --json --fail-over SIZE`;
  HTML reports include a collapsible folder tree without scripts, `--json` emits a machine-readable report,
  `--fail-over SIZE` exits with code 3 when the scanned size exceeds `SIZE`, `--fast` reads the NTFS Master File
  Table of a whole drive (administrator only, also reporting deduplicated disk usage across hard links), and
  `--deleted` lists the deleted files of a whole drive, `--recover DIR` copying them to `DIR` on another drive.
- **Optional update check**, off by default (Options > Updates, or `strata --check-update`): at most one request a
  day to GitHub's public API, which sees your IP address and nothing about your files. It only tells you that a
  newer release exists and opens its page; Strata never downloads or installs anything by itself.
- English and French interface; light and dark theme.

| | |
|---|---|
| ![Treemap](docs/screenshots/treemap.png) | ![Clean-up](docs/screenshots/cleanup.png) |
| ![Live scan](docs/screenshots/live_scan.png) | ![System space](docs/screenshots/system_space.png) |
| ![Deleted files](docs/screenshots/deleted_files.png) | |

## Install

From the Windows Package Manager:

```bash
winget install --id LaurentVolff.Strata -e --source winget
```

This installs the per-user MSI of the latest release (no administrator rights, Start menu shortcut);
`winget uninstall LaurentVolff.Strata` removes the program, its shortcut and its registry entries, and
leaves your settings and scan history on disk.

Strata is a single `strata.exe`: no installer, no runtime to install (the C runtime is linked in; only
Windows system DLLs are needed). The window is drawn with OpenGL when the machine has it; otherwise
it tries DirectX 12 and finally falls back to pure CPU software rendering (working over RDP, on
Windows Server 2012, in VMs, and without a GPU).
`strata.exe --renderer opengl|directx|software` forces one of them.

Or download the zip of a release, unpack it anywhere and run it. Settings and scan history live in
`%APPDATA%\strata`; for a **portable** copy (USB stick, shared folder), create an empty file named
`strata.portable` next to `strata.exe` and they are kept in `strata-data` beside it instead. [PRIVACY.md](PRIVACY.md)
says what Strata stores, for how long and how to delete it. Releases also carry the same per-user MSI
(no administrator rights, Start menu shortcut, clean uninstall); see `docs/RELEASING.md` for how
releases and the winget listing are made.

If the window cannot be created, or Strata stops unexpectedly, it says so in a message box and writes `crash.log` in
the settings folder. Help > About > Copy diagnostics gives the version, Windows build and graphics driver to paste
into a bug report. `strata --cli PATH` needs no window.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+O | Choose a folder to scan |
| F5 | Refresh (scan again) |
| Ctrl+Shift+B | Stop the scan |
| Ctrl+Shift+N | New window |
| Ctrl+F | Find in the tree |
| Ctrl+1 to Ctrl+4 | Sort by size, allocated space, percent, file count |
| Ctrl+E | Expand everything |
| Arrows, Home, End, Page Up/Down, Enter | Move in the tree, expand or collapse |
| Backspace or Alt+Up | Parent folder |
| Ctrl+C | Copy the path of the selection |
| Delete | Delete the selection (asks first; Recycle Bin by default) |
| Ctrl+Shift+X | Exclude the selected folder from scans |

## Scan history from a scheduled task

Every finished scan is stored, and `--changes` stores one without opening the window, so the Changes view can fill
up by itself. For example, a scan of `C:\` every Sunday at 03:00 (adjust the path to `strata.exe`):

```bat
schtasks /Create /TN "Strata weekly snapshot" /SC WEEKLY /D SUN /ST 03:00 /TR "\"C:\Tools\strata\strata.exe\" --cli C:\ --changes"
```

A hidden run with no console exits with code 0 and stores its snapshot in `%APPDATA%\strata\snapshots`; the next run
reports what changed since the previous one. Adding `/RL HIGHEST` and `--fast` would make the scan complete and
quicker, but that variant has not been tried.

## Run

```bash
cargo run --release -- [PATH]            # GUI, PATH is scanned at startup
cargo run --release -- --cli PATH -d 3   # headless tree
cargo test                               # unit tests and windowless UI tests
pwsh tools/check.ps1                     # clippy with warnings as errors, then the tests (there is no CI on GitHub)
```

Developer flags: `--screenshot FILE.png [--view tree|treemap|chart|types|largest|oldest|duplicates|compare|cleanup|age|system|deleted] [--tab N] [--dialog options|about] [--lang fr] PATH`
renders one frame and exits (this is how the pictures above are made); `--screenshot-live` captures during the scan.
`--simulate-no-opengl` makes the OpenGL set-up fail to test the DirectX fallback, `--simulate-no-gpu`
makes both OpenGL and DirectX fail to test the CPU software fallback, and `--simulate-start-failure`
shows the message of a window that cannot be created.

## Layout of the code

| Path | Role |
|---|---|
| `src/scan/` | parallel walker (rayon), compact tree, live snapshots, NTFS MFT reader (opt-in) |
| `src/analysis/` | file types, filters, duplicates, snapshots and history, clean-up insights |
| `src/ui/` | egui app: ribbon, tree table, map, views, theme, painter glyphs; `launch.rs` picks OpenGL, DirectX or `software.rs` |
| `src/ui/app/` | deletion, Recycle Bin, dialogs, ribbon and the windowless UI tests |
| `src/spec.rs` | commands and the keyboard shortcut table |
| `src/i18n*.rs` | English source strings, French table, audited by tests (every label has French, no dead entry, "vous") |
| `src/shell*.rs`, `src/trash.rs` | Win32: open/terminal/properties, known folders, Recycle Bin, Explorer menu entry |
| `src/diag.rs` | crash log, start-up error message, diagnostics, workers that survive a panic |
| `tests/audit.rs` | the rules of the repository checked as tests: no secret, no user folder, no GitHub Actions workflow, lock file |
| `installer/`, `docs/RELEASING.md` | per-user MSI (WiX), winget manifest templates, how a release is made |
| `tools/` | `check.ps1` and `release.ps1` (local checks and release files), measurement and NTFS validation scripts, icon generator (own artwork) |

## Status and limits

- The NTFS fast scan ("Fast NTFS scan (admin)" in the ribbon, `--fast` on the command line) needs administrator
  rights and a whole drive, is off by default and falls back to the normal walker, with a banner above the tree
  saying why. A volume whose
  boot sector or `$MFT` does not add up (sizes that disagree with the drive, records that cannot be read) is refused
  the same way instead of being read with a wrong geometry. Checked against the normal scan on real drives with
  `tools/validate_mft.ps1`: a data drive (780 GB, 2,625,111 files) gives the same counts within 7 files in 8 s
  instead of 21 s; the system drive (999 GB, 6,151,492 files, 2.2 million hard links) shows 17 GB more in the
  folders the normal scan may not read and 0.04 % fewer files, in 10 s instead of 211 s on a cold cache (no faster
  once the cache is warm). A 4K-native volume (4096-byte sectors, 1 KB records) is read like the others.
- The "Deleted files" view and `--cli ... --deleted` need administrator rights and a whole NTFS drive; otherwise the
  view says why and offers to restart as administrator, and the command line exits with code 4. Checked in Windows
  Sandbox with the release build on two volumes made for it (512-byte sectors with 4 KB clusters, 4K-native sectors):
  twelve files written through the cache (a resident one, sizes from 300 bytes to 3 MB, files inside deleted folders,
  a name with an accent, an empty one) were deleted for good, and the eleven that hold data were listed with their
  full path and copied to another drive with the same SHA-256 as their originals; a destination on the drive being
  read was refused, and nothing was written to the volumes. Windows gives the records of deleted files to the next
  files created: on a volume where 24 new files were written afterwards, the deleted ones had left the list. The path
  of a file is rebuilt from the records of its folders; when one of them has been reused or cleared since, the path
  starts with an ellipsis. A volume
  with 512-byte clusters could not be made in the Sandbox (its virtual disks report 1000-byte physical sectors) and is
  covered by the unit tests only. A file deleted right after it was written may never have reached the disk: its
  clusters then hold older data, and Strata has no way to tell.
- The DirectX and CPU software fallbacks were checked on a PC by forcing the software renderer (`--renderer software`),
  making OpenGL fail (`--simulate-no-opengl`), and making both OpenGL and DirectX fail (`--simulate-no-gpu`), and
  builds have run in a Hyper-V virtual machine. The DirectX fallback adds about 5 MB to the binary, while the pure
  CPU software fallback uses GDI (`softbuffer`) and needs neither OpenGL 2.0+ nor DirectX 12 (supporting Windows
  Server 2012 / 2012 R2, RDP sessions, and VMs without GPU drivers).
- The executable is not code-signed yet, so Windows SmartScreen may warn the first time it is run.
- Network shares and OneDrive "online-only" files are scanned like any other folder; they have not been tested
  specifically.
- Windows is the target platform. Linux builds and passes its tests; macOS is not maintained.
- Memory for `C:\Windows` (measured with `tools/measure.ps1`): about 230 MB peak and about 160 MB once the
  scan is done (110 MB of that is the window itself); about 1 GB peak for a 3.75 M-file drive.

## Provenance

Strata is an independent project. The source code, the icon (generated by `tools/make_icon.py`),
the theme, the menu table and the English and French strings were all written for it. Apart from its
Cargo dependencies, the repository contains no third-party code, artwork or translation catalogues.

## License

MIT, see `LICENSE`.
