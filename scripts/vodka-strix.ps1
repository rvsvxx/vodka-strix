<#
.SYNOPSIS
Unified interactive manager, runner, upgrader, and migrator for vodka-strix.
#>
[CmdletBinding()]
param(
    [ValidateSet('', 'series-s', 'series-x', 'setup', 'upgrade', 'migrate', 'bench-s', 'bench-x')]
    [string]$Action = ''
)

$ErrorActionPreference = 'Stop'

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Root = Split-Path -Parent $ScriptDir
$RuntimeRoot = if (Test-Path -LiteralPath (Join-Path $Root 'vodka.exe')) { $Root } else { Join-Path $Root 'runtime-z13' }
$PlayScript = Join-Path $ScriptDir 'play-strix.ps1'
$GetRuntimes = Join-Path $ScriptDir 'get-runtimes.ps1'
$BenchScript = Join-Path $ScriptDir 'bench-z13.ps1'
$RepoSlug = 'rvsvxx/vodka-strix'

function Get-DataRoot {
    $sibling = Join-Path (Split-Path -Parent $Root) 'vodka-z13-data'
    if (Test-Path -LiteralPath $sibling) { return $sibling }
    return (Join-Path $env:LOCALAPPDATA 'vodka-strix')
}

function Invoke-FetchRuntimes {
    if (-not (Test-Path -LiteralPath $GetRuntimes)) {
        throw "Missing $GetRuntimes"
    }
    Write-Host "[vodka-strix] Downloading/verifying D3D12, FSR, XeSS, and SDL3..." -ForegroundColor Cyan
    & $GetRuntimes -Destination $RuntimeRoot -Components D3D12,FSR,XeSS,SDL3

    $shaderDir = Join-Path $RuntimeRoot 'shader-replace'
    $hasLocalShaders = (Test-Path -LiteralPath $shaderDir) -and (@(Get-ChildItem -LiteralPath $shaderDir -Filter '*.dxil' -File -ErrorAction SilentlyContinue).Count -gt 0)
    try {
        Write-Host "[vodka-strix] Checking replacement shaders..." -ForegroundColor Cyan
        & $GetRuntimes -Destination $RuntimeRoot -Components Shaders
    } catch {
        Write-Warning "Could not download replacement shaders: $($_.Exception.Message)"
        if ($hasLocalShaders) {
            Write-Host "[vodka-strix] Existing local shaders in '$shaderDir' were kept intact." -ForegroundColor Yellow
        } else {
            Write-Host "[vodka-strix] D3D12, FSR, XeSS, and SDL3 are ready. Upstream skuza-oss/vodka is offline (HTTP 451); copy an existing shader-replace folder via Option 7 if you have one." -ForegroundColor Yellow
        }
    }
}

function Invoke-MigrateRunner {
    $src = (Read-Host "Enter path to your previous runner folder, runtime-z13, or shader-replace folder (or press Enter to check %LOCALAPPDATA%\larp)").Trim().Trim('"')
    $destData = Join-Path (Get-DataRoot) 'data'
    New-Item -ItemType Directory -Force -Path $destData | Out-Null

    if ($src -and (Test-Path -LiteralPath $src)) {
        $oldGamePath = Join-Path $src 'game-path.txt'
        if (Test-Path -LiteralPath $oldGamePath) {
            Copy-Item -LiteralPath $oldGamePath -Destination (Join-Path $Root 'game-path.txt') -Force
            Write-Host "[migrate] Copied game-path.txt" -ForegroundColor Green
        }
        $srcRoots = @($src, (Join-Path $src 'runtime-z13')) | Where-Object { Test-Path -LiteralPath $_ -PathType Container }
        foreach ($sr in $srcRoots) {
            foreach ($sub in @('D3D12', 'd3d12', 'fsr', 'xess', 'sdl3')) {
                $s = Join-Path $sr $sub
                $d = Join-Path $RuntimeRoot $sub
                if ((Test-Path -LiteralPath $s -PathType Container) -and -not (Test-Path -LiteralPath $d)) {
                    Copy-Item -LiteralPath $s -Destination $d -Recurse -Force
                    Write-Host "[migrate] Copied runtime folder: $sub" -ForegroundColor Green
                }
            }
            $sdlSrc = Join-Path $sr 'SDL3.dll'
            $sdlDst = Join-Path $RuntimeRoot 'SDL3.dll'
            if ((Test-Path -LiteralPath $sdlSrc -PathType Leaf) -and -not (Test-Path -LiteralPath $sdlDst)) {
                Copy-Item -LiteralPath $sdlSrc -Destination $sdlDst -Force
                Write-Host "[migrate] Copied SDL3.dll" -ForegroundColor Green
            }
        }

        # Smart shader-replace copy: accepts the folder itself, a root build folder, runtime-z13, or a nested shader-replace\shader-replace folder
        $shaderDst = Join-Path $RuntimeRoot 'shader-replace'
        $dstDxil = if (Test-Path -LiteralPath $shaderDst) { @(Get-ChildItem -LiteralPath $shaderDst -Filter '*.dxil' -File -ErrorAction SilentlyContinue).Count } else { 0 }
        if ($dstDxil -eq 0) {
            $shaderCandidates = @(
                $src,
                (Join-Path $src 'shader-replace'),
                (Join-Path $src 'runtime-z13\shader-replace'),
                (Join-Path $src 'shader-replace\shader-replace')
            )
            $foundShader = $null
            foreach ($cand in $shaderCandidates) {
                if ((Test-Path -LiteralPath $cand -PathType Container) -and (@(Get-ChildItem -LiteralPath $cand -Filter '*.dxil' -File -ErrorAction SilentlyContinue).Count -gt 0)) {
                    $foundShader = $cand
                    break
                }
            }
            if ($foundShader) {
                New-Item -ItemType Directory -Force -Path $shaderDst | Out-Null
                Copy-Item -Path (Join-Path $foundShader '*') -Destination $shaderDst -Recurse -Force
                $copied = @(Get-ChildItem -LiteralPath $shaderDst -Filter '*.dxil' -File -ErrorAction SilentlyContinue).Count
                Write-Host "[migrate] Copied $copied .dxil shaders into shader-replace from $foundShader" -ForegroundColor Green
            } else {
                Write-Host "[migrate] No .dxil files found in '$src' (checked folder, shader-replace, and runtime-z13\shader-replace)." -ForegroundColor Yellow
            }
        } else {
            Write-Host "[migrate] Existing shader-replace already has $dstDxil .dxil files (kept)." -ForegroundColor DarkGray
        }

        $srcData = Join-Path $src 'data'
        if (Test-Path -LiteralPath $srcData) {
            Copy-Item -LiteralPath (Join-Path $srcData '*') -Destination $destData -Recurse -Force
            Write-Host "[migrate] Copied saves and settings from $srcData" -ForegroundColor Green
        }
    }

    $localLarp = Join-Path $env:LOCALAPPDATA 'larp\data'
    if ((-not $src) -and (Test-Path -LiteralPath $localLarp)) {
        Copy-Item -LiteralPath (Join-Path $localLarp '*') -Destination $destData -Recurse -Force
        Write-Host "[migrate] Copied saves and settings from $localLarp" -ForegroundColor Green
    }

    Write-Host "[migrate] Done. Your existing saves and game path are ready for vodka-strix." -ForegroundColor Cyan
}

function Invoke-UpgradeStrix {
    Write-Host "[upgrade] Checking latest release on GitHub ($RepoSlug)..." -ForegroundColor Cyan
    $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$RepoSlug/releases/latest" -Headers @{ 'User-Agent' = 'vodka-strix-updater' }
    $tag = $release.tag_name
    Write-Host "[upgrade] Latest release: $tag ($($release.name))" -ForegroundColor Green

    $cpuInfo = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
    $defaultVariant = if ($cpuInfo -match 'AI MAX|AI 3\d\d|9\d{3}X') { 'znver5' } else { 'x86_64-v3' }
    $choice = (Read-Host "Select build variant: [1] x86_64-v3 (portable AVX2) or [2] znver5 (Zen 5 native) [Default: $defaultVariant]").Trim()
    $variant = switch ($choice) {
        '1' { 'x86_64-v3' }
        '2' { 'znver5' }
        default { $defaultVariant }
    }

    $asset = $release.assets | Where-Object { $_.name -like "*-$variant.zip" } | Select-Object -First 1
    if (-not $asset) {
        throw "Could not find asset matching *-$variant.zip in release $tag."
    }

    $tmpDir = Join-Path $env:TEMP "vodka-strix-upgrade-$tag"
    New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
    $zipPath = Join-Path $tmpDir $asset.name
    $extractDir = Join-Path $tmpDir 'extracted'

    Write-Host "[upgrade] Downloading $($asset.name)..." -ForegroundColor Cyan
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $zipPath

    $shaAsset = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1
    if ($shaAsset) {
        $shaText = (Invoke-WebRequest -Uri $shaAsset.browser_download_url).Content
        $expectedLine = ($shaText -split "`n" | Where-Object { $_ -match [regex]::Escape($asset.name) } | Select-Object -First 1)
        if ($expectedLine) {
            $expectedHash = ($expectedLine.Trim() -split '\s+')[0].ToLowerInvariant()
            $actualHash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actualHash -ne $expectedHash) {
                throw "SHA-256 mismatch for $($asset.name): expected $expectedHash, got $actualHash"
            }
            Write-Host "[upgrade] SHA-256 verified ($actualHash)" -ForegroundColor Green
        }
    }

    Expand-Archive -LiteralPath $zipPath -DestinationPath $extractDir -Force

    # Preserve game-path.txt, runtimes (d3d12, fsr, xess, sdl3, shader-replace), and user data
    $exeSrc = Join-Path $extractDir 'vodka.exe'
    if (Test-Path -LiteralPath $exeSrc) {
        Copy-Item -LiteralPath $exeSrc -Destination (Join-Path $RuntimeRoot 'vodka.exe') -Force
    }
    foreach ($item in @('PLAY_SERIES_S.cmd', 'PLAY_SERIES_X.cmd', 'VODKA_STRIX.cmd', 'README.md', 'LICENSE')) {
        $p = Join-Path $extractDir $item
        if (Test-Path -LiteralPath $p) {
            Copy-Item -LiteralPath $p -Destination (Join-Path $Root $item) -Force
        }
    }
    foreach ($dir in @('scripts', 'presets')) {
        $d = Join-Path $extractDir $dir
        if (Test-Path -LiteralPath $d) {
            Copy-Item -LiteralPath $d -Destination $Root -Recurse -Force
        }
    }

    Remove-Item -LiteralPath $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "[upgrade] Upgraded to $tag ($variant). Your game-path.txt, runtimes, saves, and settings were preserved." -ForegroundColor Green
}

function Invoke-EnableLargePages {
    Write-Host "[large-pages] Checking Windows 2 MB Large Pages privilege (SeLockMemoryPrivilege)..." -ForegroundColor Cyan
    $current = (whoami /priv | Select-String 'SeLockMemoryPrivilege')
    if ($current -and ($current.Line -match 'Enabled|Disabled')) {
        Write-Host "[large-pages] Privilege already assigned to this account:" -ForegroundColor Green
        Write-Host "  $($current.Line.Trim())"
        Write-Host "[large-pages] play-strix.ps1 automatically sets MIMALLOC_ALLOW_LARGE_OS_PAGES=1 on systems with >16 GB RAM."
        return
    }
    Write-Host "[large-pages] SeLockMemoryPrivilege is not currently assigned to $env:USERDOMAIN\$env:USERNAME." -ForegroundColor Yellow
    Write-Host "  This requires a one-time Administrator step in Local Security Policy (secpol.msc):"
    Write-Host "  Security Settings -> Local Policies -> User Rights Assignment -> Lock pages in memory -> Add '$env:USERDOMAIN\$env:USERNAME'"
    Write-Host "  Then sign out and back in. After that, play-strix.ps1 uses 2 MB Large Pages automatically (>16 GB RAM)."
    $open = (Read-Host "Open Local Security Policy (secpol.msc) now? [y/N]").Trim()
    if ($open -match '^(y|yes)$') {
        Start-Process secpol.msc
    }
}

function Invoke-RunConsole([string]$Console, [switch]$Benchmark) {
    $params = @{ Console = $Console }
    if ($Benchmark) { $params['Benchmark'] = $true }
    & $PlayScript @params
    if ($Benchmark -and (Test-Path -LiteralPath $BenchScript)) {
        & $BenchScript -Console $Console
    }
}

if ($Action) {
    switch ($Action) {
        'series-s' { Invoke-RunConsole 'series-s' }
        'series-x' { Invoke-RunConsole 'series-x' }
        'bench-s'  { Invoke-RunConsole 'series-s' -Benchmark }
        'bench-x'  { Invoke-RunConsole 'series-x' -Benchmark }
        'setup'    { Invoke-FetchRuntimes }
        'migrate'  { Invoke-MigrateRunner }
        'upgrade'  { Invoke-UpgradeStrix }
    }
    return
}

while ($true) {
    Clear-Host
    Write-Host "=============================================" -ForegroundColor Cyan
    Write-Host "            vodka-strix Launcher             " -ForegroundColor Cyan
    Write-Host "=============================================" -ForegroundColor Cyan
    Write-Host "1. Play - Xbox Series S (Ultra Quality, 33-36+ FPS)"
    Write-Host "2. Play - Xbox Series X (Ultra Quality, 30-33+ FPS)"
    Write-Host "3. Benchmark - Xbox Series S"
    Write-Host "4. Benchmark - Xbox Series X"
    Write-Host "5. Pre-compile Shaders (Offline Cache)"
    Write-Host "6. Download / Verify Runtimes (D3D12, FSR, XeSS, SDL3, Shaders)"
    Write-Host "7. Migrate Saves & Runtimes from Another Runner Build"
    Write-Host "8. Upgrade vodka-strix to Latest GitHub Release"
    Write-Host "9. Check / Enable 2 MB Large Pages (Zen 5 TLB Boost)"
    Write-Host "0. Exit"
    Write-Host ""
    $sel = (Read-Host "Choose an option").Trim()
    switch ($sel) {
        '1' { Invoke-RunConsole 'series-s'; pause }
        '2' { Invoke-RunConsole 'series-x'; pause }
        '3' { Invoke-RunConsole 'series-s' -Benchmark; pause }
        '4' { Invoke-RunConsole 'series-x' -Benchmark; pause }
        '5' { & $PlayScript -PrepareOnly; pause }
        '6' { Invoke-FetchRuntimes; pause }
        '7' { Invoke-MigrateRunner; pause }
        '8' { Invoke-UpgradeStrix; pause }
        '9' { Invoke-EnableLargePages; pause }
        '0' { return }
        default { Write-Host "Invalid option." -ForegroundColor Yellow; Start-Sleep -Seconds 1 }
    }
}
