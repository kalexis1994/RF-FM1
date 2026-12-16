# Both builds publish only the finished archive. The private test library
# uses a freshly installed copy so even repeated builds of a version work.
param(
    [Parameter(Mandatory)][string]$Store,
    [switch]$Pi4
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$dist = Join-Path $root 'dist'
$target = Join-Path $root 'target'
$name = if ($Pi4) { 'RF-FM1-linux-aarch64.rfplugin' } else { 'RF-FM1.rfplugin' }
$work = Join-Path $target ('rfpack-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $work 'package'
$archive = Join-Path $work $name
New-Item -ItemType Directory -Force $dist | Out-Null
New-Item -ItemType Directory "$stage/lib" | Out-Null
$rollback = @()
try {
    Copy-Item "$root/package/*" $stage -Recurse
    Copy-Item "$root/LICENSE.fm1-emu" $stage
    & "$PSScriptRoot/stage-firmware.ps1" -Stage $stage
    if ($Pi4) {
        $manifest = "$stage/rackforge-plugin.toml"
        $template = Get-Content $manifest -Raw
        $windows = 'windows-x86_64 = "lib/rf_fm1_plugin.dll"'
        if (!$template.Contains($windows)) { throw 'Unexpected package template' }
        $template.Replace($windows, 'linux-aarch64 = "lib/librf_fm1_plugin.so"') | Set-Content $manifest -Encoding utf8NoBOM
        Copy-Item "$target/aarch64-unknown-linux-gnu/release/librf_fm1_plugin.so" "$stage/lib"
    } else {
        Copy-Item "$target/release/rf_fm1_plugin.dll" "$stage/lib"
    }
    & $Store pack $stage $archive
    if ($LASTEXITCODE) { throw 'Could not pack plugin' }

    if (!$Pi4) {
        $id = 'org.rackforge.rffm1'
        $storeRoot = "$target/audition/plugin-store"
        & $Store install-local $archive "$work/store"
        if ($LASTEXITCODE) { throw 'Could not install test plugin' }
        # Replace only RF-FM1's generated files. Keep the session, other
        # plugins and user settings in the audition library intact.
        foreach ($part in 'packages','records') {
            $parent = "$storeRoot/$part"
            $current = "$parent/$id"
            New-Item -ItemType Directory -Force $parent | Out-Null
            $current = [IO.Path]::GetFullPath($current)
            if (Test-Path -LiteralPath $current) {
                $resolved = (Resolve-Path -LiteralPath $current).Path
                if ($resolved -ne $current -or (Get-Item -LiteralPath $resolved).LinkType) { throw 'Unexpected audition directory' }
                Move-Item -LiteralPath $resolved -Destination "$work/old-$part"
            }
            $rollback += $part
            Move-Item -LiteralPath "$work/store/$part/$id" -Destination $current
        }
        & $Store enable $id $storeRoot
        if ($LASTEXITCODE) { throw 'Could not enable test plugin' }
    }
    $output = Join-Path $dist $name
    [IO.File]::Move($archive, $output, $true)
    Write-Output "Built $output"
} catch {
    foreach ($part in $rollback) {
        $current = [IO.Path]::GetFullPath("$storeRoot/$part/$id")
        if (Test-Path -LiteralPath $current) {
            if ((Resolve-Path -LiteralPath $current).Path -ne $current) { throw 'Unexpected audition directory' }
            Move-Item -LiteralPath $current -Destination "$work/failed-$part"
        }
        if (Test-Path -LiteralPath "$work/old-$part") {
            Move-Item -LiteralPath "$work/old-$part" -Destination $current
        }
    }
    throw
} finally {
    $resolved = (Resolve-Path -LiteralPath $work).Path
    if ((Test-Path -LiteralPath $archive) -and (Test-Path "$work/old-*")) {
        Write-Warning "Recovery files retained in $work"
    } elseif ($resolved -eq $work -and (Split-Path $resolved -Parent) -eq $target -and !(Get-Item -LiteralPath $resolved).LinkType) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
