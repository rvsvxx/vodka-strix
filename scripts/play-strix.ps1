<#
.SYNOPSIS
Portable launcher for vodka-strix (AMD RDNA 3.5 / Strix Halo / Strix Point UMA optimized).
#>
[CmdletBinding()]
param(
    [string]$Game,
    [string]$Resolution = '',
    [ValidateSet('series-s', 'series-x')]
    [string]$Console = 'series-s',
    [switch]$PrepareOnly,
    [switch]$Benchmark,
    [switch]$CardTimes
)

$ErrorActionPreference = 'Stop'

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Root = Split-Path -Parent $ScriptDir
if (-not $Resolution) {
    $ResFile = Join-Path $Root 'resolution.txt'
    if (Test-Path -LiteralPath $ResFile) {
        $Resolution = (Get-Content -LiteralPath $ResFile -Raw).Trim()
    }
    if (-not $Resolution) {
        $Resolution = '1920x1080'
    }
}
$RuntimeRoot = $Root
$VodkaExe = Join-Path $RuntimeRoot 'vodka.exe'
if (-not (Test-Path -LiteralPath $VodkaExe)) {
    $AltRoot = Join-Path $Root 'runtime-z13'
    $AltExe = Join-Path $AltRoot 'vodka.exe'
    if (Test-Path -LiteralPath $AltExe) {
        $RuntimeRoot = $AltRoot
        $VodkaExe = $AltExe
    } else {
        throw "vodka.exe not found beside scripts folder ($VodkaExe) or in runtime-z13 ($AltExe)."
    }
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

$SiblingDataRoot = Join-Path (Split-Path -Parent $Root) 'vodka-z13-data'
$DataRoot = if (Test-Path -LiteralPath $SiblingDataRoot) { $SiblingDataRoot } else { Join-Path $env:LOCALAPPDATA 'vodka-strix' }
$env:LARP_DATA_DIR = Join-Path $DataRoot 'data'
$env:LARP_CACHE_DIR = Join-Path $DataRoot 'cache'
New-Item -ItemType Directory -Force -Path $env:LARP_DATA_DIR, $env:LARP_CACHE_DIR | Out-Null

$env:LARP_FSR_PATH = Join-Path $RuntimeRoot 'fsr'
$env:LARP_XESS_PATH = Join-Path $RuntimeRoot 'xess'
$D3D12Core = Join-Path $RuntimeRoot 'D3D12\D3D12Core.dll'
if (-not (Test-Path -LiteralPath $D3D12Core -PathType Leaf)) {
    throw @"
Missing D3D12 Agility SDK: $D3D12Core
Without D3D12\D3D12Core.dll beside vodka.exe, Windows fails with 0x887E0003 and the game crashes on startup.
Fix: Run Option 6 (Download runtimes) in VODKA_STRIX.cmd, or run: .\scripts\get-runtimes.ps1 -Components D3D12,FSR,XeSS,SDL3
"@
}

$ShaderDir = Join-Path $RuntimeRoot 'shader-replace'
$HasDxil = (Test-Path -LiteralPath $ShaderDir -PathType Container) -and (Get-ChildItem -LiteralPath $ShaderDir -Filter '*.dxil' -File -ErrorAction SilentlyContinue | Select-Object -First 1)
if (-not $HasDxil) {
    throw @"
Missing replacement shaders in: $ShaderDir
Expected at least one .dxil file. Upstream skuza-oss/vodka is offline (HTTP 451), so fresh installs cannot auto-download shader-replace.
Fix: Copy a working shader-replace folder into '$ShaderDir', or import it via Option 7 in VODKA_STRIX.cmd.
"@
}
$env:LARP_SHADER_REPLACE = $ShaderDir

# Ensure no stale upscaler locks remain in the environment (all F10 upscaler options stay unlocked)
Remove-Item Env:LARP_UPSCALER -ErrorAction SilentlyContinue
Remove-Item Env:LARP_UPSCALER_SCALE -ErrorAction SilentlyContinue

# Sync per-console unlocked settings profile (seed from presets/ on first run, never overwriting existing user profiles)
$TitleDataDir = Join-Path $env:LARP_DATA_DIR '7952987A'
New-Item -ItemType Directory -Force -Path $TitleDataDir | Out-Null
$ActiveSettings = Join-Path $TitleDataDir 'settings.ini'
$ProfileSettings = Join-Path $TitleDataDir "settings-$Console.ini"
$PresetSettings = Join-Path $Root "presets\settings-$Console.ini"
if (-not (Test-Path -LiteralPath $ProfileSettings) -and (Test-Path -LiteralPath $PresetSettings)) {
    Copy-Item -LiteralPath $PresetSettings -Destination $ProfileSettings -Force
}
if (Test-Path -LiteralPath $ProfileSettings) {
    Copy-Item -LiteralPath $ProfileSettings -Destination $ActiveSettings -Force
}

# Seed OptiScaler preset on first run when OptiScaler proxy DLL is present (never overwrite user tweaks)
$OptiProxy = Join-Path $RuntimeRoot 'dxgi.dll'
$OptiIni = Join-Path $RuntimeRoot 'OptiScaler.ini'
$OptiPreset = Join-Path $Root 'presets\OptiScaler.ini'
if ((Test-Path -LiteralPath $OptiProxy) -and (Test-Path -LiteralPath $OptiPreset)) {
    if (-not (Test-Path -LiteralPath $OptiIni)) {
        Copy-Item -LiteralPath $OptiPreset -Destination $OptiIni -Force
        Write-Host "[vodka-strix] Seeded OptiScaler.ini from presets\OptiScaler.ini"
    } else {
        Write-Host "[vodka-strix] OptiScaler detected in $RuntimeRoot (keeping existing OptiScaler.ini)"
    }
}

if ($CardTimes) {
    $env:LARP_CARD_TIMES = '1'
    Write-Host "[vodka-strix] GPU per-pass profiler enabled (LARP_CARD_TIMES=1)"
}

if ($Benchmark) {
    $LogsDir = Join-Path $DataRoot 'logs'
    New-Item -ItemType Directory -Force -Path $LogsDir | Out-Null
    $ts = Get-Date -Format 'yyyyMMdd-HHmmss'
    $env:LARP_FRAMETIMES = Join-Path $LogsDir "frametimes-$Console-$ts.csv"
    $env:LARP_HITCH_MS = '65'
    Write-Host "[vodka-strix] Recording $Console frametimes to $($env:LARP_FRAMETIMES)"
}

# Strix Halo / RDNA 3.5 UMA performance defaults (F10 upscaler & quality modes unlocked)
$env:LARP_RESOLUTION = $Resolution
$env:LARP_FRAME_RATE = '60'
$env:LARP_ASYNC_COMPUTE = '1'
$env:LARP_THIN_THREADS = '6'
$env:LARP_TEXEVENT_THREADS = '2'
$env:LARP_THIN_PRIORITY = 'above'
$env:LARP_THIN_BOOST = 'highest'
$env:LARP_SEND_AS_PREPARED = '1'
$env:LARP_SEND_AS_PREPARED_MIN_WEIGHT = '160'
$env:LARP_SEND_AS_PREPARED_PARTS = '2'
$env:LARP_SUBMIT_AHEAD = if ($Console -eq 'series-x') { '0' } else { '1' }
$env:LARP_HEAP_DIRECT = '1'
$env:LARP_HEAP_GAP = '4096'
$env:LARP_OBJECT_DIRECT = '1'
Remove-Item Env:LARP_KEEP_SRV_LAYOUT -ErrorAction SilentlyContinue
$env:LARP_RT_FAST_TRACE = 'all'
$env:LARP_DSTORAGE_BARRIER_PRIO = '1'
if (-not $env:MIMALLOC_ALLOW_LARGE_OS_PAGES) {
    $totalRamGiB = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
    if ($totalRamGiB -gt 16) {
        $env:MIMALLOC_ALLOW_LARGE_OS_PAGES = '1'
    }
}
$env:LARP_ANISOTROPY = '0'
$env:LARP_MIP_BIAS = '0'
$env:LARP_SPARSE_CHECK = '0'
$env:LARP_WAIT_SPIN_US = '0'
$env:LARP_AMD_FAST_FP = '1'
$env:LARP_COHERENT_VIEWS = '0'
$env:LARP_KILLS_GO_ON = '0'
$env:LARP_BVH_FENCES = '1'
$env:LARP_HEAP_FIRST_LANE = '1'
$env:LARP_HEAT_HAZE = '0'
$env:LARP_LAZY_PIPELINES = '1'
$env:LARP_IN_WORLD_PIPELINE_WORKERS = '1'
$env:LARP_PIPELINE_WAIT_MS = '4'
$env:LARP_FSR_VERSION = '3.1'
$env:LARP_FG_PAUSE_SPEED = '0'
$env:LARP_FG_MOTION_BLUR = '0'
$env:LARP_FSR_FG_PROXY = '1'
$env:LARP_EVEN_PACING = '0'
$env:LARP_VSYNC = '0'
$env:LARP_SKIP_INTRO = '1'
$env:LARP_RT = 'hardware'

Push-Location $RuntimeRoot
try {
    if ($PrepareOnly) {
        & $VodkaExe prepare-shaders (Split-Path -Parent $GameExe) --pipelines
    } elseif ($CardTimes) {
        $LogsDir = Join-Path $DataRoot 'logs'
        New-Item -ItemType Directory -Force -Path $LogsDir | Out-Null
        $tsLog = Get-Date -Format 'yyyyMMdd-HHmmss'
        $ProfileLog = Join-Path $LogsDir "profile-$Console-$tsLog.log"
        Write-Host "[vodka-strix] Saving GPU profile output to $ProfileLog"
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            & $VodkaExe run $GameExe --execute --console $Console 2>&1 | ForEach-Object {
                if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.ToString() } else { $_ }
            } | Tee-Object -FilePath $ProfileLog
        } finally {
            $ErrorActionPreference = $prevEap
        }
    } else {
        & $VodkaExe run $GameExe --execute --console $Console
    }
} finally {
    if (-not $PrepareOnly -and (Test-Path -LiteralPath $ActiveSettings)) {
        Copy-Item -LiteralPath $ActiveSettings -Destination $ProfileSettings -Force
    }
    Pop-Location
}
