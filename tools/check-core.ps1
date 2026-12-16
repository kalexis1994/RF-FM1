# Exercise the installed DLL with the same Core library as Desktop.
param([switch]$InstallOnly)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $lib = Join-Path $PWD 'target/audition'
    $deps = (Resolve-Path '../rackforge/target/rf-fm1-ui/release/deps').Path
    $core = Get-ChildItem "$deps/librackforge_core-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    # Use a fresh data directory so local firmware cannot mask an incomplete package.
    $packages = @(Get-ChildItem "$lib/plugin-store/packages/org.rackforge.rffm1" -Directory)
    if ($packages.Count -ne 1) { throw 'Expected one version in the prepared audition.' }
    $cleanData = Join-Path $PWD 'target/install-probe/data'
    if (Test-Path "$cleanData/plugins/org.rackforge.rffm1/*.fwsc") { throw 'Install probe must not have an external firmware.' }
    rustc +1.98.0-x86_64-pc-windows-msvc --edition 2024 --extern "rackforge_core=$($core.FullName)" -L "dependency=$deps" tools/check-install.rs -o target/check-install.exe
    if ($LASTEXITCODE) { throw 'Build the matching RackForge Desktop first.' }
    & ./target/check-install.exe $packages[0].FullName $cleanData
    if ($LASTEXITCODE) { throw 'Clean installation could not load the firmware.' }
    if ($InstallOnly) { return }
    rustc +1.98.0-x86_64-pc-windows-msvc --edition 2024 -O --extern "rackforge_core=$($core.FullName)" -L "dependency=$deps" tools/check-core.rs -o target/check-core.exe
    if ($LASTEXITCODE) { throw 'Build the matching RackForge Desktop first.' }
    & ./target/check-core.exe $lib $packages[0].FullName
    if ($LASTEXITCODE) { throw 'Core integration test failed.' }
} finally {
    Pop-Location
}
