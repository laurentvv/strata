# Releasing Strata

Nothing runs on GitHub: there is no CI and no workflow on a tag (billing). The release files are built on
the maintainer's machine by `tools/release.ps1` and published by hand.

## 1. Check a build without releasing anything

```powershell
pwsh tools/check.ps1                     # clippy with warnings as errors, then the tests
pwsh tools/release.ps1 -Tag dev-<commit> # the release files of the current commit, in dist\
```

`tools/release.ps1` runs the tests, then:

1. builds `strata.exe` with the static C runtime and Control Flow Guard, and with the folders of the
   machine (`C:\Users\<name>\.cargo`, `.rustup`, the repository) remapped to neutral names;
2. searches the binary for a user folder and for the Visual C++ runtime, and stops if it finds either;
3. builds the per-user MSI with WiX 5 (`dotnet tool install --global wix --version 5.0.2`);
4. packs `strata-<tag>-windows-x64.zip` (the program, README, LICENSE and a portable-mode marker to
   rename) and writes a `.sha256` file for the zip and for the MSI.

Try the MSI on a clean Windows before publishing it: copy it (and `tools\test_msi.ps1`) into a Windows
Sandbox and run `pwsh tools/test_msi.ps1 -Msi <file>.msi`. It installs per user, runs the program from
the installed copy, uninstalls it and checks that nothing is left.

## 2. Release

1. Bump `version` in `Cargo.toml` (the MSI takes its version from it), merge.
2. Update `RELEASE_NOTES.md` at the repository root (features, known limits, measurements). A test checks
   that its title names the version of `Cargo.toml`, so notes from an earlier release are never published
   by mistake.
3. Push the tag: `git tag v0.1.0 && git push origin v0.1.0`.
4. Build: `pwsh tools/release.ps1` (the tag must be `v<version>`), try the files.
5. Create the release as a draft with the four files, check it on GitHub, then press *Publish release*:

   ```powershell
   gh release create v0.1.0 dist\strata-v0.1.0-windows-x64.zip dist\strata-v0.1.0-windows-x64.zip.sha256 dist\strata-v0.1.0-windows-x64.msi dist\strata-v0.1.0-windows-x64.msi.sha256 --verify-tag --draft --title "Strata v0.1.0" --notes-file RELEASE_NOTES.md
   ```

## 3. winget (optional, public)

winget lists a manifest that points at the public MSI of a published release; it hosts nothing itself.
Manifests are proposed by pull request to <https://github.com/microsoft/winget-pkgs>, which runs an automatic
validation (antivirus scan, silent install) before a moderator merges.

```powershell
winget install Microsoft.WingetCreate
wingetcreate new https://github.com/laurentvv/strata/releases/download/v0.1.0/strata-v0.1.0-windows-x64.msi
```

`wingetcreate` fills the manifest (the files in `installer/winget` show the expected shape, identifier
`LaurentVolff.Strata`), validates it and opens the pull request from your GitHub account. The default-locale
manifest carries `PrivacyUrl`, which the repository's policy 1.5.1 asks for because Strata stores a scan history
and settings: keep it on `https://github.com/laurentvv/strata/blob/main/PRIVACY.md`, and keep that page true to
what the program stores. Later versions:
`wingetcreate update LaurentVolff.Strata --version <new> --urls <new msi url> --submit`.
Before submitting, check the generated default-locale manifest still carries `ReleaseNotes` (and `ReleaseNotesUrl`):
`wingetcreate update` can drop the properties the published version carried, and the winget-pkgs validator refuses
an update that loses one — it happened to 0.2.0, merged without it. The template in `installer/winget` shows the
properties and the audit test enforces them.
The program is unsigned: SmartScreen shows "unknown publisher" until it is signed or has built up a reputation;
the options for signing it are in [SIGNING.md](SIGNING.md).
