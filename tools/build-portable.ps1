# Run from PowerShell 7. The interpreter is self-contained and never imports a JIT.
param([string]$Store)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/host-tools.ps1"
if (!$Store) { $Store = Find-RackForgeExecutable 'rackforge-store' }
$Store = (Resolve-Path -LiteralPath $Store).Path
$flags = $env:CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $source = py -3 tools/prepare-pi-jit.py --portable
    if ($LASTEXITCODE -or !$source) { throw 'Could not prepare the portable interpreter' }
    $paths = 'paths=["' + $source + '/fm1-isa","' + $source + '/fm1-core","' + $source + '/fm1-soc"]'
    $env:CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS = '-C target-feature=+simd128 -C link-arg=--max-memory=67108864'
    cargo build --locked --release --target wasm32-unknown-unknown --config $paths -p rf-fm1-portable
    if ($LASTEXITCODE) { throw 'Could not build the portable plugin' }
    $stage = 'target/portable/package'
    $release = 'dist/release'
    New-Item -ItemType Directory -Force $stage,$release | Out-Null
    Copy-Item package/* $stage -Recurse -Force
    Copy-Item LICENSE.fm1-emu $stage
    & "$PSScriptRoot/stage-firmware.ps1" -Stage $stage
    $component = @'
[component]
abi = "wasm-v1"
path = "component.wasm"
runtime_descriptor = "metadata/runtime.json"
parameter_schema = "metadata/parameters.json"
preset_catalog = "metadata/presets.json"
'@
    $manifest = Get-Content -Raw package/rackforge-plugin.toml
    if ($manifest -notmatch '\[binaries\]') { throw 'Unexpected native manifest template' }
    ($manifest -replace '(?m)^\[binaries\]\r?\nwindows-x86_64 = [^\r\n]+', $component) |
        Set-Content "$stage/rackforge-plugin.toml" -Encoding utf8NoBOM
    Copy-Item target/wasm32-unknown-unknown/release/rf_fm1_portable.wasm "$stage/component.wasm"
    cargo run --locked -p rf-fm1-portable --example export_portable_metadata -- "$stage/metadata"
    if ($LASTEXITCODE) { throw 'Could not export portable metadata' }
    $archive = Join-Path $root ("target/portable/" + [guid]::NewGuid().ToString("N") + ".rfplugin")
    & $Store pack $stage $archive
    if ($LASTEXITCODE) { throw 'Could not pack the portable plugin' }
    [IO.File]::Move($archive, (Join-Path $root "$release/RF-FM1-Portable.rfplugin"), $true)
} finally {
    Pop-Location
    $env:CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS = $flags
}
