# Build a standalone Linux/aarch64 archive without installing it on either host.
param([string]$Store, [switch]$UpstreamJit)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$hostRoot = Join-Path (Split-Path -Parent $root) 'rackforge'
if (!$Store) {
    $Store = Join-Path $hostRoot 'target/rf-fm1-host/release/rackforge-store.exe'
    if (!(Test-Path $Store)) { $Store = Join-Path $hostRoot 'target/release/rackforge-store.exe' }
}
$Store = (Resolve-Path $Store).Path
$oldLinker = $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER
$oldFlags = $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS
Push-Location $root
try {
    if (!(Test-Path 'target/zig-tools/ziglang/zig.exe')) {
        py -3 -m pip install --target target/zig-tools ziglang==0.14.1
        if ($LASTEXITCODE) { throw 'Could not install local cross linker' }
    }
    $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "$root/tools/zig-pi4.cmd"
    $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = '-C target-cpu=cortex-a72'
    $jitArgs = @()
    if (!$UpstreamJit) {
        $pi = py -3 "$PSScriptRoot/prepare-pi-jit.py"
        if ($LASTEXITCODE -or !$pi) { throw 'Could not prepare ARM64 JIT' }
        $jitArgs = @('--config', ('paths=["' + $pi + '/fm1-isa","' + $pi + '/fm1-core","' + $pi + '/fm1-soc"]'), '--features', 'rf-fm1-plugin/pi4-jit')
    }
    cargo build @jitArgs --locked --release --target aarch64-unknown-linux-gnu -p rf-fm1-plugin -p rf-fm1-lab -j 4
    if ($LASTEXITCODE) { throw 'RF-FM1 cross build failed' }

    & "$PSScriptRoot/pack.ps1" -Store $Store -Pi4
} finally {
    $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = $oldLinker
    $env:CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = $oldFlags
    Pop-Location
}
