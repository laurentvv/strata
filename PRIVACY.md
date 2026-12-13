# Privacy policy

Strata is an open-source disk space analyzer for Windows, published under the MIT licence at
<https://github.com/laurentvv/strata> and maintained by its author (GitHub: `laurentvv`). This page is the
privacy policy of the program. Last updated: 2026-12-13, for Strata 0.1.1.

## The short version

- Strata has no account, no telemetry, no usage statistics and no advertising.
- Everything it remembers about your scans and settings stays in one folder on your own disk, in plain
  files that you can open and delete. Its one setting outside that folder, the Explorer menu entry, is
  described below.
- It makes one kind of network request, asking GitHub whether a newer release exists, and only when you
  ask for it: by turning the option on, or with `strata --check-update`. The option is off by default.

## What Strata keeps on your computer

The folder is `%APPDATA%\strata` (usually `C:\Users\<name>\AppData\Roaming\strata`). For a portable copy (an
empty file named `strata.portable` next to `strata.exe`) it is `strata-data`, beside the program.

| File | What it holds | Why |
|---|---|---|
| `settings.json` | Your options (view, sorting, columns, language, theme, window size); the last folder scanned and up to 10 recent ones; the folders you excluded from scans; the items you told Clean-up to stop offering; for the update check, whether it is on, when it last ran and a version you chose to skip | Restoring your setup and your lists at the next start |
| `snapshots\*.json` | One file per recorded scan: the scanned path, the date and time, and for every folder under it its relative path, its size, its size on disk and its number of files. File names and file dates are not stored | The Changes view and the size-over-time chart: what grew, shrank, appeared or vanished since an earlier scan |
| `snapshots\*__index.json` | The date and the three totals (size, size on disk, files) of every recorded scan of a folder | Drawing the chart without reading the snapshots |
| `crash.log` | Written only when something fails: date and time, Strata version, Windows version and build, whether it ran as administrator and as a portable copy, how the window was being drawn (the graphics driver's own description, when known), the thread, the error message and the place in the source code | Understanding a bug from a report |

A snapshot is recorded after each scan that runs to the end in the window (rescanning a single folder from
the right-click menu does not record one), and on the command line with `--changes`. A scan that you stop
is not recorded. While saving, Strata first writes a temporary file with the extension `.tmp` next to the
file being saved and then renames it; if the program is stopped at that moment, the temporary file stays
there, with the same content, and you can delete it.

- **In memory only**: file names, sizes and dates, and the duplicate and age analyses are held while the
  window is open and gone when it closes.
- **Only when you ask**: exports (the *Export* button of the ribbon, or `--export` on the command line) are
  written where you choose, and they contain the paths, sizes and dates of your files and folders. A snapshot
  you save yourself holds folders only, like the automatic ones.
- **Explorer menu**: if you tick *Show in the Explorer context menu*, Strata writes the path of the program
  under `HKEY_CURRENT_USER\Software\Classes` so that Explorer can offer *Analyze with Strata*; unticking it
  removes the keys. Apart from that, the program reads one Windows value (light or dark theme) and writes
  nothing in the registry; the installer only adds what Windows needs to list and uninstall it.

## How long it is kept, and how to delete it

| Data | Kept | Removed |
|---|---|---|
| Settings | Until you delete them | A missing or unreadable `settings.json` gives the default settings |
| Snapshots | The 20 most recent of each scanned path | Older ones are deleted as new ones are recorded; there is no other time limit, so a folder scanned once keeps its snapshot until you delete it |
| Chart index | 500 points per scanned path | The oldest points are dropped |
| `crash.log` | Until you delete it | A log over 256 KiB is started afresh |

Strata has no button to erase this data. To delete it, close Strata and delete `%APPDATA%\strata` (or
`strata-data`); Strata recreates what it needs. **Uninstalling Strata does not delete this folder**: it removes
the program, its shortcut and its registry entries and leaves your settings, snapshots and crash log in
place. Delete the folder yourself to remove everything.

Strata never copies this folder anywhere. On a computer managed with roaming profiles, Windows itself may
synchronise `%APPDATA%` between computers; that is a Windows setting, not something Strata does.

## The optional update check

The check is off by default. It runs when you tick *Check for a newer version when Strata starts* (Options >
Updates): once at each start, and not again within 24 hours of the previous check.

- **The request**: one HTTPS request to `https://api.github.com/repos/laurentvv/strata/releases/latest`, through
  the proxy settings of Windows when there are any. It carries the program name and version (`Strata/0.1.1`
  as user agent) and no data about you: no path, no file name, no size, no scan result, no setting, no
  diagnostic. Strata has no installation identifier, and sends no account, cookie or token.
- **What GitHub receives**: your IP address, the time of the request, the program name and version, and the
  standard headers of any web request. GitHub
  (Microsoft) processes that request under its own
  [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).
- **What happens next**: when a newer release exists, a banner says so. The release page opens in your browser
  only if you click *Open the download page*. Strata downloads and installs nothing.
- **What is remembered**: the time of the last check and the version you chose to skip, in `settings.json`.
- `strata --check-update` makes one check whatever the setting, and stores nothing. A failed check (offline,
  rate limit) is silent and tried again at the next start.

## What Strata never does

It never sends telemetry, usage statistics or crash reports; it never loads an analytics or advertising
service; it never collects, sells or shares anything. The source code is public: `src/update.rs` is the only
place where the program talks to a network.

## Bug reports

You choose what goes into a report, and issues on GitHub are public. *Copy diagnostics* (Help > About) holds
only the version, the Windows build and processor architecture, whether Strata runs as administrator and as
a portable copy, and the graphics driver. `crash.log` is written without your user name, and the source
location it records loses its folder; but the error message is whatever the failing code produced, so read
the file before attaching it. Snapshots and exports contain your folder names.

## Changes and questions

When what Strata stores changes, this page is updated and the date at the top changes with it; the history of
the file on GitHub shows every version. For a question, open an issue at
<https://github.com/laurentvv/strata/issues>.

## How this page was checked

Each statement above was read in the source of version 0.1.1 and, on 2026-12-13, checked on that release in
an isolated Windows Sandbox: after installing, scanning and uninstalling, the data folder was still there;
started normally, `strata.exe` made no name lookup and no connection attempt, and with `--check-update` it
looked up `api.github.com` and nothing else.
