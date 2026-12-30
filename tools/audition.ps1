# Local Windows build. Never touches the user's installed plugin store.
param(
    [switch]$PrepareOnly,
    [switch]$UpstreamJit,
    [string]$Desktop,
    [string]$Store
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. "$PSScriptRoot/host-tools.ps1"
if (!$Desktop) { $Desktop = Find-RackForgeExecutable 'rackforge-desktop' }
if (!$Store) { $Store = Find-RackForgeExecutable 'rackforge-store' }
$Store = (Resolve-Path -LiteralPath $Store).Path
function Assert-DesktopClosed {
    if (Get-Process -Name rackforge,rackforge-desktop,RackForge-Windows-x86_64 -ErrorAction SilentlyContinue) {
        throw 'Close RackForge Desktop before loading a new audition.'
    }
}
Push-Location $root
$originalPath = $env:PATH
try {
    if (!$PrepareOnly) { Assert-DesktopClosed }
    if (Test-Path 'C:/msys64/ucrt64/bin') { $env:PATH = "C:\msys64\ucrt64\bin;$env:PATH" }
    $jitArgs = @()
    if (!$UpstreamJit) {
        $win = py -3 "$PSScriptRoot/prepare-pi-jit.py" --windows
        if ($LASTEXITCODE -or !$win) { throw 'Could not prepare the Windows emulator' }
        $jitArgs = @('--config', ('paths=["' + $win + '/fm1-isa","' + $win + '/fm1-core","' + $win + '/fm1-soc"]'))
    }
    cargo build @jitArgs --release --locked -p rf-fm1-plugin
    if ($LASTEXITCODE) { throw 'RF-FM1 build failed' }
    $library = Join-Path $root 'target/audition'
    $session = "$library/data/sessions/live.main.json"
    New-Item -ItemType Directory -Force "$library/config","$library/data/sessions" | Out-Null
    & "$PSScriptRoot/pack.ps1" -Store $Store
    $exe = Join-Path $root 'dist/rackforge.exe'
    if (!(Test-Path -LiteralPath $exe) -or (Get-FileHash $Desktop).Hash -ne (Get-FileHash $exe).Hash) {
        Copy-Item -LiteralPath $Desktop -Destination $exe -Force
    }
    Write-Output "Desktop $exe"
    $audio = "$env:LOCALAPPDATA/RackForge/config/audio.toml"
    if ((Test-Path $audio) -and !(Test-Path "$library/config/audio.toml")) {
        Copy-Item $audio "$library/config/audio.toml"
    }
    if (!(Test-Path $session)) {
        '{"schema_version":4,"session_id":"live.main","master_level":700,"master_pan":0,"active_mode":"play","active_instance_id":"desktop.org.rackforge.rffm1","selected_sounds":{"desktop.org.rackforge.rffm1":"felucca"}}' | Set-Content $session -Encoding utf8NoBOM
    }
    if (!$PrepareOnly) {
        $env:PATH = $originalPath
        & "$PSScriptRoot/start.ps1"
    }
} finally {
    $env:PATH = $originalPath
    Pop-Location
}
