# Populate only this repo's isolated audition library, never the user's store.
$ErrorActionPreference='Stop'
. "$PSScriptRoot/host-tools.ps1"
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
    Build-RackForgeProbe 'check-library' @('rackforge-core', 'rackforge-resource-host', 'rackforge-resource-api', 'rackforge-plugin-api')
    & ./target/check-library.exe $packages[0].FullName $library @files
    if ($LASTEXITCODE) { throw 'Library check failed.' }
} finally {
    Pop-Location
}
