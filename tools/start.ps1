# Launch an already prepared audition. No installation or compilation.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$desktop = Join-Path $root 'dist/rackforge.exe'
$library = Join-Path $root 'target/audition'
if (!(Test-Path -LiteralPath $desktop) -or !(Test-Path -LiteralPath "$library/data/sessions/live.main.json")) {
    throw 'Build the panel host and run tools/audition.ps1 -PrepareOnly first.'
}
if (Get-Process -Name rackforge,rackforge-desktop,RackForge-Windows-x86_64 -ErrorAction SilentlyContinue) {
    throw 'Close the previous RackForge Desktop before launching the RF-FM1 test library.'
}
$process = Start-Process -FilePath $desktop -WorkingDirectory (Split-Path $desktop) -ArgumentList @('--rackforge-root', ('"' + $library + '"')) -RedirectStandardError "$library/desktop.log" -RedirectStandardOutput "$library/stdout.log" -WindowStyle Normal -PassThru
if ($process.WaitForExit(3500)) { throw "Desktop exited. See $library/desktop.log" }
Write-Output "Launched RackForge Desktop, PID $($process.Id). Log in $library/desktop.log"
