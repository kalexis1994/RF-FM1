# Stage verified upstream release files only in the generated package.
param([Parameter(Mandatory)][string]$Stage)
$ErrorActionPreference = 'Stop'
$cache = Join-Path (Split-Path -Parent $PSScriptRoot) 'firmware'
$dest = Join-Path $Stage 'firmware'
New-Item -ItemType Directory -Force $cache,$dest | Out-Null
$release = 'https://github.com/hugelton/Felucca/releases/download/v1.8.5'
$assets = @{
    'felucca-1.8.5.fwsc' = 'c4d82ec1a7f9fc2bfac3becaae0c871144d9143a7b79659bfce7fd8e7e95688f'
    'felucca-1.8.5-source.tar.gz' = 'bf54e08c2bb3a27515269980e00a111fcad44d9e956eeaffd0958c71c2d8e515'
}
foreach ($name in $assets.Keys) {
    $file = Join-Path $cache $name
    if (!(Test-Path -LiteralPath $file)) {
        Invoke-WebRequest -Uri "$release/$name" -OutFile $file
    }
    if ((Get-FileHash -LiteralPath $file).Hash -ne $assets[$name]) {
        throw "Unexpected SHA-256 for $name"
    }
    Copy-Item -LiteralPath $file -Destination $dest
}
# Keep the complete source intact and expose notices alongside the firmware.
tar -xzf "$dest/felucca-1.8.5-source.tar.gz" -C $dest --strip-components 1 felucca-1.8.5/LICENSE felucca-1.8.5/LICENSES felucca-1.8.5/CREDITS.md felucca-1.8.5/LICENSING.md
if ($LASTEXITCODE) { throw 'Could not extract Felucca notices' }
