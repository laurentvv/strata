# Builds the release files on this machine, so that nothing runs on GitHub (no CI there: billing) and
# nothing of this machine ends up in the files. Same steps as the workflow that used to do it:
#   1. the tests;
#   2. strata.exe with the static C runtime and the folders of this machine remapped to neutral names;
#   3. the binary is searched for a user folder and for the Visual C++ runtime (a leak stops here);
#   4. the per-user MSI (WiX 5: dotnet tool install --global wix --version 5.0.2);
#   5. the zip (program, README, LICENSE, portable marker) with a SHA-256 file for both, in dist\.
#   pwsh tools/release.ps1 [-Tag v0.1.2] [-SkipTests]
# The tag names the files: v<version of Cargo.toml> unless given (dev-<commit> for a trial build).
# Nothing is uploaded: see docs/RELEASING.md for the release and the winget submission.
param(
    [string]$Tag,
    [switch]$SkipTests
)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:CARGO_TERM_COLOR = "always"

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $Tag) { $Tag = "v$version" }
if ($Tag -ne "v$version" -and $Tag -notmatch '^dev-[0-9a-f]{7,40}$') {
    throw "The tag '$Tag' is neither v$version nor dev-<commit>."
}
$exe = "target\release\strata.exe"
$msi = "strata-$Tag-windows-x64.msi"
$name = "strata-$Tag-windows-x64"

if (-not $SkipTests) {
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw "tests failed" }
}

# RUSTFLAGS replaces .cargo/config.toml, so the static C runtime and the hardening asked for there are
# repeated here. Paths are remapped in both separator styles (build scripts print forward slashes).
$flags = @('-C', 'target-feature=+crt-static', '-C', 'control-flow-guard')
$maps = @{
    (Get-Location).Path         = '.'
    "$env:USERPROFILE\.cargo"   = 'cargo'
    "$env:USERPROFILE\.rustup"  = 'rustup'
}
foreach ($from in $maps.Keys) {
    $flags += "--remap-path-prefix=$from=$($maps[$from])"
    $flags += "--remap-path-prefix=$($from.Replace('\', '/'))=$($maps[$from])"
}
$env:RUSTFLAGS = $flags -join ' '
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "build failed" }

# The program is one file: it must run on a clean machine and must not tell where it was built.
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
$pattern = '(?i)([A-Z]:[\\/][^\0"]*)?[\\/]Users[\\/][^\0"\\/]+|[\\/]\.cargo[\\/]registry|[\\/]\.rustup[\\/]toolchains'
$hits = [regex]::Matches($text, $pattern) | ForEach-Object Value | Sort-Object -Unique
if ($hits) { $hits | Select-Object -First 10; throw 'build-machine paths are embedded in strata.exe' }
if ($text -match '(?i)vcruntime140') { throw 'strata.exe still needs the Visual C++ runtime DLL' }
"strata.exe: {0:N1} MB, no build-machine paths, no Visual C++ runtime dependency." -f ((Get-Item $exe).Length / 1MB)

if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
    throw "The WiX toolset is needed: dotnet tool install --global wix --version 5.0.2"
}
New-Item -ItemType Directory -Force dist | Out-Null
wix build installer/strata.wxs -arch x64 -d Version=$version -d StrataExe=$exe -o "dist\$msi"
if ($LASTEXITCODE -ne 0) { throw "wix build failed" }
Get-ChildItem dist -Filter *.wixpdb | Remove-Item   # WiX's own symbols: not a release file

$stage = Join-Path $env:TEMP ("strata-release-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path (Join-Path $stage $name) -Force | Out-Null
try {
    Copy-Item $exe, README.md, LICENSE -Destination (Join-Path $stage $name)
    # An empty marker next to the program switches it to portable mode (data in strata-data\).
    Set-Content -Path (Join-Path $stage "$name\strata.portable.example") -Value 'Rename this file to strata.portable to keep settings and scan history next to strata.exe.'
    Compress-Archive -Path (Join-Path $stage $name) -DestinationPath "dist\$name.zip" -Force
}
finally {
    Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
}
foreach ($file in "$name.zip", $msi) {
    $hash = (Get-FileHash "dist\$file" -Algorithm SHA256).Hash.ToLower()
    "$hash  $file`n" | Set-Content -NoNewline -Encoding ascii "dist\$file.sha256"
    "SHA256 $hash  $file"
}
"Release files are in dist\ (nothing was uploaded)."
