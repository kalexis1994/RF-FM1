# Run with PowerShell 7. Firmware stays in the local, ignored firmware directory.
param([switch]$CompareInterpreter)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $firmware = 'firmware/felucca-1.8.5.fwsc'
    $expected = 'c4d82ec1a7f9fc2bfac3becaae0c871144d9143a7b79659bfce7fd8e7e95688f'
    if (-not (Test-Path -LiteralPath $firmware)) {
        New-Item -ItemType Directory -Path firmware -Force | Out-Null
        Invoke-WebRequest -Uri 'https://github.com/hugelton/Felucca/releases/download/v1.8.5/felucca-1.8.5.fwsc' -OutFile $firmware
    }
    if ((Get-FileHash -LiteralPath $firmware -Algorithm SHA256).Hash -ne $expected) {
        throw "Unexpected firmware digest. Check $firmware against the upstream release."
    }
    cargo build --locked --release -p rf-fm1-lab
    if ($LASTEXITCODE -ne 0) { throw 'Lab build failed' }

    $dir = Join-Path 'artifacts' (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
    New-Item -ItemType Directory -Path $dir | Out-Null
    $cases = @(
        @{ Name = 'felucca'; Block = 128; Channel = 1; Mode = 'jit' }
        @{ Name = 'odd'; Block = 257; Channel = 1; Mode = 'jit' }
        @{ Name = 'quiet'; Block = 128; Channel = 0; Mode = 'jit' }
    )
    if ($CompareInterpreter) {
        $cases += @{ Name = 'reference'; Block = 128; Channel = 1; Mode = 'interpreter' }
    }
    foreach ($case in $cases) {
        $wav = Join-Path $dir ($case.Name + '.wav')
        $lines = & ./target/release/rf-fm1-lab $firmware $wav $case.Block $case.Channel $case.Mode
        if ($LASTEXITCODE -ne 0) { throw "Render failed for $wav" }
        $lines | Tee-Object -FilePath (Join-Path $dir 'results.txt') -Append
        if (-not ($lines -match '^lcd_pixels=57600 nonuniform=true$')) { throw "Blank LCD for $wav" }
        $pcm = if ($case.Channel -eq 0) {
            'bbbf3baab8a5dc22f0ccabe9c9e753a0ec5a58713d6eab66ea37813498a1625a'
        } else {
            'b53dbee353c1c3c194e2c83a33a26519059a37162352d0fb1eb91ecded59afcd'
        }
        if (-not ($lines -match "pcm_sha256=$pcm$")) { throw "PCM differs from the baseline for $wav" }
    }
    Write-Output "Felucca regression passed in $dir"
} finally {
    Pop-Location
}
