<#
.SYNOPSIS
Two-stage Zen 5 Profile-Guided Optimization (PGO) builder for vodka-strix.

.DESCRIPTION
Stage 1 (-Stage Instrument): Builds an instrumented znver5 binary into target-pgo-gen\z13\vodka.exe,
backs up runtime-z13\vodka.exe, and installs the instrumented binary so you can run a 2-3 minute
representative gameplay session (driving + city + menus) to collect .profraw files.

Stage 2 (-Stage MergeBuild): Merges all collected .profraw files with llvm-profdata.exe from the
active Rust toolchain, builds the final Fat-LTO znver5 PGO binary into target\z13\vodka.exe, and
deploys it to runtime-z13\vodka.exe.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Instrument', 'MergeBuild')]
    [string]$Stage,
    [ValidateSet('series-s', 'series-x')]
    [string]$Console = 'series-s'
)

$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
$RuntimeRoot = Join-Path $Root 'runtime-z13'
$PgoDir = Join-Path $env:LOCALAPPDATA 'vodka-strix-pgo'
$ProfData = Join-Path $PgoDir 'vodka-strix-znver5.profdata'
$BaseFlags = '-C target-cpu=znver5 -C llvm-args=-unroll-threshold=300'

function Find-LlvmProfData {
    $cmd = Get-Command llvm-profdata -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $sysroot = (& rustc --print sysroot).Trim()
    $found = Get-ChildItem -Path $sysroot -Recurse -Filter 'llvm-profdata.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($found) { return $found.FullName }
    throw "llvm-profdata.exe not found in PATH or rustc sysroot ($sysroot). Install llvm-tools: rustup component add llvm-tools"
}

Push-Location $Root
try {
    if ($Stage -eq 'Instrument') {
        New-Item -ItemType Directory -Force -Path $PgoDir | Out-Null
        Get-ChildItem -Path $PgoDir -Filter '*.profraw' -ErrorAction SilentlyContinue | Remove-Item -Force

        $GenTarget = Join-Path $Root 'target-pgo-gen'
        $env:RUSTFLAGS = "$BaseFlags -C profile-generate=$PgoDir"
        $env:CARGO_TARGET_DIR = $GenTarget
        $env:LLVM_PROFILE_FILE = Join-Path $PgoDir 'vodka-%p-%m.profraw'

        Write-Host "[pgo] Stage 1: Building instrumented znver5 vodka.exe..." -ForegroundColor Cyan
        $ErrorActionPreference = 'Continue'
        & cargo build --profile z13 -p larp
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { throw "Instrumented build failed with exit code $code." }

        $liveExe = Join-Path $RuntimeRoot 'vodka.exe'
        $bakExe = Join-Path $RuntimeRoot 'vodka.exe.pre-pgo'
        if ((Test-Path -LiteralPath $liveExe) -and -not (Test-Path -LiteralPath $bakExe)) {
            Copy-Item -LiteralPath $liveExe -Destination $bakExe -Force
            Write-Host "[pgo] Backed up current binary to $bakExe" -ForegroundColor Yellow
        }
        Copy-Item -LiteralPath (Join-Path $GenTarget 'z13\vodka.exe') -Destination $liveExe -Force

        Write-Host "[pgo] Instrumented binary installed to $liveExe" -ForegroundColor Green
        Write-Host "[pgo] Next: run 2-3 minutes of normal gameplay (city + driving) with:" -ForegroundColor Cyan
        Write-Host "  `$env:LLVM_PROFILE_FILE='$PgoDir\vodka-%p-%m.profraw'; .\PLAY_SERIES_S.cmd"
        Write-Host "[pgo] Then close the game cleanly and run:" -ForegroundColor Cyan
        Write-Host "  .\scripts\build-pgo-z13.ps1 -Stage MergeBuild"
    } else {
        $profRaw = @(Get-ChildItem -Path $PgoDir -Filter '*.profraw' -ErrorAction SilentlyContinue)
        if ($profRaw.Count -eq 0) {
            throw "No .profraw files found in $PgoDir. Run Stage 1 and play a short session first."
        }

        $llvmProfData = Find-LlvmProfData
        Write-Host "[pgo] Merging $($profRaw.Count) profile file(s) with $llvmProfData..." -ForegroundColor Cyan
        & $llvmProfData merge -o $ProfData @($profRaw | ForEach-Object { $_.FullName })
        if ($LASTEXITCODE -ne 0) { throw "llvm-profdata merge failed with exit code $LASTEXITCODE." }

        $UseTarget = Join-Path $Root 'target'
        $env:RUSTFLAGS = "$BaseFlags -C profile-use=$ProfData -C llvm-args=-pgo-warn-missing-function"
        $env:CARGO_TARGET_DIR = $UseTarget

        Write-Host "[pgo] Stage 2: Building PGO Fat-LTO znver5 vodka.exe..." -ForegroundColor Cyan
        $ErrorActionPreference = 'Continue'
        & cargo build --profile z13 -p larp
        $code = $LASTEXITCODE
        $ErrorActionPreference = 'Stop'
        if ($code -ne 0) { throw "PGO build failed with exit code $code." }

        $liveExe = Join-Path $RuntimeRoot 'vodka.exe'
        Copy-Item -LiteralPath (Join-Path $UseTarget 'z13\vodka.exe') -Destination $liveExe -Force
        Write-Host "[pgo] Deployed PGO Fat-LTO znver5 binary to $liveExe" -ForegroundColor Green
    }
} finally {
    Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    Pop-Location
}
