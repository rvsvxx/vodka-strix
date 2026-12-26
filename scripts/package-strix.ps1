<#
.SYNOPSIS
Builds and packages vodka-strix release ZIPs (x86_64-v3 and znver5) + SHA256SUMS.txt into dist/.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Version,
    [switch]$SkipBuild,
    [switch]$IncludeShaders
)

$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $Root 'dist'
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

$variants = @(
    @{ Name = 'x86_64-v3'; Flags = '-C target-cpu=x86-64-v3 -C llvm-args=-unroll-threshold=300'; TargetDir = 'target-v3' },
    @{ Name = 'znver5';    Flags = '-C target-cpu=znver5 -C llvm-args=-unroll-threshold=300';    TargetDir = 'target' }
)

$hashes = New-Object System.Collections.Generic.List[string]

Push-Location $Root
try {
    foreach ($v in $variants) {
        $exePath = Join-Path $Root "$($v.TargetDir)\z13\vodka.exe"
        if (-not $SkipBuild) {
            Write-Host "[package] Building $($v.Name) into $($v.TargetDir)..." -ForegroundColor Cyan
            $env:RUSTFLAGS = $v.Flags
            $env:CARGO_TARGET_DIR = Join-Path $Root $v.TargetDir
            $ErrorActionPreference = 'Continue'
            & cargo build --profile z13 -p larp
            $code = $LASTEXITCODE
            $ErrorActionPreference = 'Stop'
            if ($code -ne 0) { throw "Cargo build failed for $($v.Name) with exit code $code." }
        }
        if (-not (Test-Path -LiteralPath $exePath)) {
            throw "Missing built binary at $exePath"
        }

        $stage = Join-Path $env:TEMP "vodka-strix-$Version-$($v.Name)"
        if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
        New-Item -ItemType Directory -Force -Path $stage, (Join-Path $stage 'scripts'), (Join-Path $stage 'presets') | Out-Null

        Copy-Item -LiteralPath $exePath -Destination (Join-Path $stage 'vodka.exe') -Force
        $builtLauncher = Join-Path $Root 'strix-launcher\src-tauri\target\release\vodka-strix-launcher.exe'
        $launcherExe = if (Test-Path -LiteralPath $builtLauncher -PathType Leaf) { $builtLauncher } else { Join-Path $Root 'vodka-strix-launcher.exe' }
        if (Test-Path -LiteralPath $launcherExe -PathType Leaf) {
            Copy-Item -LiteralPath $launcherExe -Destination (Join-Path $stage 'vodka-strix-launcher.exe') -Force
        }
        foreach ($f in @('VODKA_STRIX.cmd', 'PLAY_SERIES_S.cmd', 'PLAY_SERIES_X.cmd', 'README.md', 'CHANGELOG.md', 'LICENSE')) {
            Copy-Item -LiteralPath (Join-Path $Root $f) -Destination (Join-Path $stage $f) -Force
        }
        foreach ($s in @('vodka-strix.ps1', 'play-strix.ps1', 'get-runtimes.ps1', 'bench-z13.ps1', 'shader-pack.sha256')) {
            Copy-Item -LiteralPath (Join-Path $Root "scripts\$s") -Destination (Join-Path $stage "scripts\$s") -Force
        }
        Copy-Item -Path (Join-Path $Root 'presets\*.ini') -Destination (Join-Path $stage 'presets') -Force

        $localShaders = Join-Path $Root 'runtime-z13\shader-replace'
        if ($IncludeShaders) {
            if (-not (Test-Path -LiteralPath $localShaders -PathType Container)) {
                throw "IncludeShaders requested but $localShaders does not exist."
            }
            Copy-Item -LiteralPath $localShaders -Destination (Join-Path $stage 'shader-replace') -Recurse -Force
            Write-Host "[package] Bundled shader-replace from $localShaders" -ForegroundColor Cyan
        } else {
            Write-Warning "shader-replace is not bundled (pass -IncludeShaders to include runtime-z13\shader-replace). Fresh installs will need shader-replace copied manually since upstream skuza-oss/vodka is offline (HTTP 451)."
        }

        $zipName = "vodka-strix-$Version-$($v.Name).zip"
        $zipPath = Join-Path $DistDir $zipName
        if (Test-Path -LiteralPath $zipPath) { Remove-Item -LiteralPath $zipPath -Force }
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal
        Remove-Item -LiteralPath $stage -Recurse -Force

        $sha = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
        $hashes.Add("$sha  $zipName")
        Write-Host "[package] Created $zipPath ($sha)" -ForegroundColor Green
    }

    $sumsFile = Join-Path $DistDir 'SHA256SUMS.txt'
    $hashes | Out-File -FilePath $sumsFile -Encoding ascii
    Write-Host "[package] Wrote $sumsFile" -ForegroundColor Green
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    Pop-Location
}
