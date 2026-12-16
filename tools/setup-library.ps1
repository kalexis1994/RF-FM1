# Populate only this repo's isolated audition library, never the user's store.
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $library = Join-Path $PWD 'target/audition'
    $packages = @(Get-ChildItem "$library/plugin-store/packages/org.rackforge.rffm1" -Directory)
    if ($packages.Count -ne 1) { throw 'First run ./tools/audition.ps1 -PrepareOnly' }
    $dir = Join-Path $PWD 'firmware/community'
    New-Item -ItemType Directory -Force $dir | Out-Null
    $files = foreach ($item in (Get-Content package/web/community.json -Raw | ConvertFrom-Json).firmwares) {
        if ($item.file -eq 'felucca-1.8.5.fwsc') { continue }
        if ($item.file -notmatch '^[a-zA-Z0-9+._-]+\.fwsc$') { throw 'Invalid firmware name' }
        $file = Join-Path $dir $item.file
        if (!(Test-Path -LiteralPath $file)) {
            Invoke-WebRequest -Uri $item.url -OutFile $file
        }
        if ((Get-FileHash -LiteralPath $file).Hash -ne $item.sha256) { throw "Unexpected SHA-256 for $file" }
        $file
    }
    $deps = (Resolve-Path '../rackforge/target/rf-fm1-ui/release/deps').Path
    $libs=@()
    foreach($crate in 'rackforge_core','rackforge_resource_host','rackforge_resource_api','rackforge_plugin_api') {
        $rlib = Get-ChildItem "$deps/lib$crate-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        $libs += '--extern',"$crate=$($rlib.FullName)"
    }
    rustc +1.98.0-x86_64-pc-windows-msvc --edition 2024 -O @libs -L "dependency=$deps" tools/check-library.rs -o target/check-library.exe
    if($LASTEXITCODE){throw 'Compile failed'}
    & ./target/check-library.exe $packages[0].FullName $library @files
    if ($LASTEXITCODE) { throw 'Library check failed.' }
} finally {
    Pop-Location
}
