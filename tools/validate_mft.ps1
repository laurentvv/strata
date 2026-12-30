# Compares the NTFS fast scan (--fast) with the regular scan on a whole drive.
# Must run in an ELEVATED PowerShell (the fast scan reads \\.\X: directly).
#   pwsh tools/validate_mft.ps1 -Drive D: [-Exe target\release\strata.exe]
# Totals can differ slightly: the regular scan cannot read protected folders (counted as errors) and
# the drive may change between the two runs. Large gaps point to a parsing problem.
param(
    [Parameter(Mandatory)][string]$Drive,
    [string]$Exe = "target\release\strata.exe"
)
$ErrorActionPreference = "Stop"
$env:NO_COLOR = "1"
$id = [Security.Principal.WindowsIdentity]::GetCurrent()
if (-not (New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Run this script from an elevated (administrator) PowerShell."
}
$root = $Drive.TrimEnd('\') + '\'

function Run-Scan([string[]]$extra) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $out = & $Exe --cli $root -d 0 @extra 2>&1 | Out-String
    $sw.Stop()
    # "on disk" may be followed by a note on hard links: "1.2 GB unique across 3400 hard links".
    $m = [regex]::Match($out, 'Scanned:\s+(?<size>.+?) \((?<disk>.+?) on disk(?<note>[^)]*)\) in (?<files>\d+) files across (?<dirs>\d+) directories; (?<err>\d+) errors')
    [pscustomobject]@{
        Mode    = if ($out -match 'Mode: NTFS Master File Table') { 'MFT' } else { 'walker' }
        Parsed  = $m.Success
        Seconds = [math]::Round($sw.Elapsed.TotalSeconds, 1)
        Size    = $m.Groups['size'].Value
        OnDisk  = $m.Groups['disk'].Value
        Files   = [int64]$m.Groups['files'].Value
        Dirs    = [int64]$m.Groups['dirs'].Value
        Errors  = $m.Groups['err'].Value
        Note    = $m.Groups['note'].Value
        Raw     = $out
    }
}

$walk = Run-Scan @()
$fast = Run-Scan @('--fast')
$walk, $fast | Format-Table Mode, Seconds, Size, OnDisk, Files, Dirs, Errors -AutoSize
foreach ($r in $walk, $fast) {
    if (-not $r.Parsed) {
        Write-Warning "The result line of the $($r.Mode) scan was not recognised; last lines of its output:"
        $r.Raw -split "`n" | Select-Object -Last 6 | ForEach-Object { "  $($_.Trim())" }
    }
    if ($r.Note) { "{0}: {1}" -f $r.Mode, $r.Note.TrimStart(',') }
}
if ($fast.Mode -ne 'MFT') {
    Write-Warning "The fast scan fell back to the walker:"
    $fast.Raw -split "`n" | Select-String -Pattern 'Fast NTFS' | ForEach-Object { $_.Line.Trim() }
    return
}
"Files: fast {0:N0} vs walker {1:N0} ({2:P2} difference)" -f $fast.Files, $walk.Files, (($fast.Files - $walk.Files) / [math]::Max(1, $walk.Files))
"Dirs:  fast {0:N0} vs walker {1:N0} ({2:P2} difference)" -f $fast.Dirs, $walk.Dirs, (($fast.Dirs - $walk.Dirs) / [math]::Max(1, $walk.Dirs))
