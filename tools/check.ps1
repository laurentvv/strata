# The checks every change must pass before a pull request. The project has no CI on GitHub: they run here.
#   pwsh tools/check.ps1 [-Build] [-Locked]
# Clippy with warnings as errors on every target, then the tests. -Build also builds the release binary;
# -Locked refuses a Cargo.lock that does not match Cargo.toml (use it before a release).
param(
    [switch]$Build,
    [switch]$Locked
)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:CARGO_TERM_COLOR = "always"
# An array even with one element: a bare string would be splatted letter by letter.
$lock = [string[]]$(if ($Locked) { "--locked" })

cargo clippy --all-targets @lock -- -D warnings
if ($LASTEXITCODE -ne 0) { throw "clippy failed" }
cargo test @lock
if ($LASTEXITCODE -ne 0) { throw "tests failed" }
if ($Build) {
    cargo build --release @lock
    if ($LASTEXITCODE -ne 0) { throw "release build failed" }
}
"Checks passed."
