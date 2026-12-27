# Exercise the installed DLL with the same Core library as Desktop.
param([switch]$InstallOnly)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/host-tools.ps1"
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $lib = Join-Path $PWD 'target/audition'
    # Use a fresh data directory so local firmware cannot mask an incomplete package.
    $packages = @(Get-ChildItem "$lib/plugin-store/packages/org.rackforge.rffm1" -Directory)
    if ($packages.Count -ne 1) { throw 'Expected one version in the prepared audition.' }
    $cleanData = Join-Path $PWD 'target/install-probe/data'
    if (Test-Path "$cleanData/plugins/org.rackforge.rffm1/*.fwsc") { throw 'Install probe must not have an external firmware.' }
    Build-RackForgeProbe 'check-install' @('rackforge-core', 'rackforge-surface-runtime')
    & ./target/check-install.exe $packages[0].FullName $cleanData
    if ($LASTEXITCODE) { throw 'Clean installation could not load the firmware.' }
    if ($InstallOnly) { return }
    Build-RackForgeProbe 'check-core' @('rackforge-core')
    & ./target/check-core.exe $lib $packages[0].FullName
    if ($LASTEXITCODE) { throw 'Core integration test failed.' }
} finally {
    Pop-Location
}
