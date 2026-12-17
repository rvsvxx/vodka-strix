<#
.SYNOPSIS
Portable launcher for vodka-strix (AMD RDNA 3.5 / Strix Halo / Strix Point UMA optimized).
#>
[CmdletBinding()]
param(
    [string]$Game,
    [string]$Resolution = '1920x1080',
    [ValidateSet('series-s', 'series-x')]
    [string]$Console = 'series-s',
    [switch]$PrepareOnly
)

$ErrorActionPreference = 'Stop'

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Root = Split-Path -Parent $ScriptDir
$VodkaExe = Join-Path $Root 'vodka.exe'
if (-not (Test-Path -LiteralPath $VodkaExe)) {
    throw "vodka.exe not found beside scripts folder ($VodkaExe)."
}

$SavedPathFile = Join-Path $Root 'game-path.txt'
if (-not $Game) {
    if (Test-Path -LiteralPath $SavedPathFile) {
        $Game = (Get-Content -LiteralPath $SavedPathFile -Raw).Trim()
    }
    if (-not $Game -or -not (Test-Path -LiteralPath $Game)) {
        $Game = (Read-Host "Enter full path to your game folder (or game executable)").Trim().Trim('"')
        if (-not $Game -or -not (Test-Path -LiteralPath $Game)) {
            throw "Game path not found: '$Game'"
        }
        $Game | Out-File -FilePath $SavedPathFile -Encoding utf8 -NoNewline
    }
}

$GameExe = if (Test-Path -LiteralPath $Game -PathType Leaf) {
    $Game
} else {
    $cfg = Join-Path $Game 'MicrosoftGame.Config'
    if (-not (Test-Path -LiteralPath $cfg)) {
        throw "MicrosoftGame.Config not found in '$Game'."
    }
    [xml]$xml = Get-Content -LiteralPath $cfg
    $exeName = $xml.Game.ExecutableList.Executable[0].Name
    if (-not $exeName) { $exeName = $xml.Game.ExecutableList.Executable.Name }
    Join-Path $Game $exeName
}

$DataRoot = Join-Path $env:LOCALAPPDATA 'vodka-strix'
$env:LARP_DATA_DIR = Join-Path $DataRoot 'data'
$env:LARP_CACHE_DIR = Join-Path $DataRoot 'cache'
New-Item -ItemType Directory -Force -Path $env:LARP_DATA_DIR, $env:LARP_CACHE_DIR | Out-Null

$env:LARP_FSR_PATH = Join-Path $Root 'fsr'
$env:LARP_XESS_PATH = Join-Path $Root 'xess'
$env:LARP_SHADER_REPLACE = Join-Path $Root 'shader-replace'

# Strix Halo / RDNA 3.5 UMA performance defaults
$env:LARP_RESOLUTION = $Resolution
$env:LARP_FRAME_RATE = '60'
$env:LARP_ASYNC_COMPUTE = '1'
$env:LARP_SUBRENDER_WORKERS = '5'
$env:LARP_SEND_AS_PREPARED = '1'
$env:LARP_SUBMIT_AHEAD = '1'
$env:LARP_HEAP_DIRECT = '1'
$env:LARP_OBJECT_DIRECT = '1'
$env:LARP_AMD_FAST_FP = '1'
$env:LARP_WAVE_LANES = '64'
$env:LARP_COHERENT_VIEWS = '0'
$env:LARP_KILLS_GO_ON = '0'
$env:LARP_BVH_FENCES = '1'
$env:LARP_HEAP_FIRST_LANE = '1'
$env:LARP_RT_FAST_TRACE = '1'
$env:LARP_MIP_BIAS = '-0.5'
$env:LARP_HEAT_HAZE = '0'
$env:LARP_LAZY_PIPELINES = '1'
$env:LARP_PIPELINE_WAIT_MS = '4'
$env:LARP_THIN_PRIORITY = 'above'
$env:LARP_THIN_BOOST = 'highest'
$env:LARP_FSR_VERSION = '3.1'
$env:LARP_FG_PAUSE_SPEED = '0'
$env:LARP_FSR_FG_PROXY = '1'
$env:LARP_EVEN_PACING = '1'
$env:LARP_ALLOW_TEARING = '1'
$env:LARP_VSYNC = '0'
$env:LARP_SKIP_INTRO = '1'
$env:LARP_RT = 'hardware'

Push-Location $Root
try {
    if ($PrepareOnly) {
        & $VodkaExe prepare-shaders (Split-Path -Parent $GameExe) --pipelines
    } else {
        & $VodkaExe run $GameExe --execute --console $Console
    }
} finally {
    Pop-Location
}
