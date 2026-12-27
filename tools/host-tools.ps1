# Use the adjacent host checkout, including its own lockfile and build settings.
$hostRoot = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'rackforge'

function Find-RackForgeExecutable([string]$Name) {
    $candidates = foreach ($profile in 'release','debug','rf-fm1-ui/release','rf-fm1-host/release') {
        $file = Join-Path $hostRoot "target/$profile/$Name.exe"
        if (Test-Path -LiteralPath $file -PathType Leaf) { Get-Item -LiteralPath $file }
    }
    $latest = $candidates | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
    if (!$latest) { throw "Build $Name in $hostRoot first." }
    return $latest.FullName
}

function Build-RackForgeProbe([string]$Name, [string[]]$Crates) {
    # Cargo's top-level artifacts all come from the same build. Picking the
    # newest hashed dependency can mix incompatible feature sets or toolchains.
    $toolchain = '+1.98.0-x86_64-pc-windows-msvc'
    $build = Join-Path $hostRoot 'target'
    $packages = foreach ($crate in 'rackforge-core','rackforge-resource-host','rackforge-resource-api','rackforge-plugin-api','rackforge-surface-runtime') {
        '-p'
        $crate
    }
    Push-Location $hostRoot
    try {
        cargo $toolchain build --locked --lib -j 3 --target-dir $build @packages
        if ($LASTEXITCODE) { throw 'Could not build RackForge probe dependencies.' }
    } finally {
        Pop-Location
    }
    $libs = foreach ($crate in $Crates) {
        $id = $crate.Replace('-', '_')
        '--extern'
        "$id=$build/debug/lib$id.rlib"
    }
    rustc $toolchain --edition 2024 -O @libs -L "dependency=$build/debug/deps" "tools/$Name.rs" -o "target/$Name.exe"
    if ($LASTEXITCODE) { throw "Could not build $Name." }
}
