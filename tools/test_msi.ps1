# Installs the MSI, runs the program, uninstalls it, and checks that nothing is left: the per-user
# install must work on a clean Windows. Run it in a Windows Sandbox (copy the MSI in), or on a machine
# where Strata is not installed: an installed Strata is replaced and then removed by the uninstall.
#   pwsh tools/test_msi.ps1 -Msi dist\strata-v0.1.2-windows-x64.msi
param(
    [Parameter(Mandatory)][string]$Msi
)
$ErrorActionPreference = "Stop"
$msi = (Resolve-Path $Msi).Path
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Strata'
$lnk = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Strata\Strata.lnk'
if (Test-Path $dir) { throw "Strata is already installed in ${dir}: uninstall it first." }

$p = Start-Process msiexec.exe -ArgumentList '/i', "`"$msi`"", '/qn', '/l*v', "$env:TEMP\strata-install.log" -Wait -PassThru
if ($p.ExitCode -ne 0) { Get-Content "$env:TEMP\strata-install.log" -Tail 40; throw "install failed: $($p.ExitCode)" }
if (-not (Test-Path "$dir\strata.exe")) { throw 'strata.exe was not installed in the per-user folder' }
# In a pipeline PowerShell waits for the program (a window program is not waited for otherwise).
$version = (& "$dir\strata.exe" --version | Out-String).Trim()
if ($LASTEXITCODE -ne 0) { throw 'the installed strata.exe does not run' }
$version
if (-not (Test-Path $lnk)) { throw 'the Start menu shortcut is missing' }

# The command line works from the installed copy: a scan of a small folder and its export.
$out = & "$dir\strata.exe" --cli $env:TEMP -d 0 --export "$env:TEMP\strata-test.csv" | Out-String
if ($LASTEXITCODE -ne 0 -or -not (Test-Path "$env:TEMP\strata-test.csv")) { throw "the installed strata.exe could not scan a folder: $out" }
Remove-Item "$env:TEMP\strata-test.csv" -ErrorAction SilentlyContinue

$p = Start-Process msiexec.exe -ArgumentList '/x', "`"$msi`"", '/qn', '/l*v', "$env:TEMP\strata-uninstall.log" -Wait -PassThru
if ($p.ExitCode -ne 0) { Get-Content "$env:TEMP\strata-uninstall.log" -Tail 40; throw "uninstall failed: $($p.ExitCode)" }
if (Test-Path "$dir\strata.exe") { throw 'strata.exe is still there after uninstall' }
if (Test-Path $lnk) { throw 'the shortcut is still there after uninstall' }
"MSI installs per user ($version), runs and uninstalls cleanly."
