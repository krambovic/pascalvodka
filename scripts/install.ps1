# One-command install for this package.
#   powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 "F:\Games\YourGameFolder"
#   powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1          (asks for the folder)
#
# Does, in order: the FSR runtime, the game folder, the preflight, then launches.
param(
    [string]$GameFolder,
    [switch]$NoLaunch,
    [switch]$Force,
    [switch]$Precompile,
    [switch]$NoPrecompile
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$fail = 0

function Step([string]$n, [string]$what) {
    Write-Host ''
    Write-Host ("[$n] " + $what) -ForegroundColor White
}

Write-Host ''
Write-Host 'PascalVodka - install' -ForegroundColor Cyan
Write-Host ("  package : " + $root)

# 1. the layer is in the package already
Step 1 'Checking the package'
$missing = @()
foreach ($f in @('vodka.exe', 'd3d12.dll', 'Run-Pascal.cmd')) {
    if (Test-Path (Join-Path $root $f)) { Write-Host ("  ok   " + $f) -ForegroundColor Green }
    else { Write-Host ("  MISS " + $f) -ForegroundColor Red; $missing += $f }
}
if (-not (Test-Path (Join-Path $root 'meshemu\tools\meshemu-conv.exe'))) {
    Write-Host '  MISS meshemu\tools\meshemu-conv.exe' -ForegroundColor Red
    $missing += 'meshemu'
}
if ($missing) {
    Write-Host ''
    Write-Host 'The ZIP did not extract completely. Extract it again and re-run.' -ForegroundColor Yellow
    exit 1
}

# 2. FSR
Step 2 'Upscaler runtime (FSR)'
if (Test-Path (Join-Path $root 'fsr\amd_fidelityfx_loader_dx12.dll')) {
    Write-Host '  ok   fsr\ already there' -ForegroundColor Green
} else {
    $get = Join-Path $root 'scripts\get-runtimes.ps1'
    if (Test-Path $get) {
        Write-Host '  fetching FidelityFX (verified SHA-256, a few MB)...'
        & $get -Components FSR
        if (Test-Path (Join-Path $root 'fsr\amd_fidelityfx_loader_dx12.dll')) {
            Write-Host '  ok   fsr\ installed' -ForegroundColor Green
        } else {
            Write-Host '  FSR download failed - run .\scripts\get-runtimes.ps1 -Components FSR by hand' -ForegroundColor Yellow
            $fail++
        }
    } else {
        Write-Host '  MISS scripts\get-runtimes.ps1' -ForegroundColor Red
        $fail++
    }
}

# 3. the game folder
Step 3 'Game folder'
$import = Join-Path $root 'scripts\import-game.ps1'
if (-not (Test-Path $import)) {
    Write-Host '  MISS scripts\import-game.ps1' -ForegroundColor Red
    $fail++
} else {
    if ($GameFolder) { & $import -GameFolder $GameFolder -Force }
    elseif (Test-Path (Join-Path $root 'game-path.txt')) {
        Write-Host '  already imported:'
        & $import
    } else {
        Write-Host '  Where is the game? It is the folder holding game_scarlett_master.exe.'
        & $import
    }
    # The importer explicitly exits on both success and failure. Do not
    # accept an older remembered folder after the requested import failed.
    $importExit = $LASTEXITCODE
    $remembered = Join-Path $root 'game-path.txt'
    $imported = $false
    if ($importExit -eq 0 -and (Test-Path -LiteralPath $remembered -PathType Leaf)) {
        $folder = (Get-Content -LiteralPath $remembered -Raw | ConvertFrom-Json).folder
        $imported = Test-Path -LiteralPath (Join-Path $folder 'game_scarlett_master.exe') -PathType Leaf
    }
    if (-not $imported) { $fail++ }
}

# 4. preflight
Step 4 'Preflight'
$check = Join-Path $root 'scripts\check-install.ps1'
if (Test-Path -LiteralPath $check -PathType Leaf) {
    & $check
    if ($LASTEXITCODE -ne 0) { $fail++ }
} else {
    Write-Host '  MISS scripts\check-install.ps1' -ForegroundColor Red
    $fail++
}

if ($fail) {
    Write-Host ''
    Write-Host ("$fail step(s) need attention - see above.") -ForegroundColor Yellow
    Write-Host 'Fix those and run this again; nothing else is required.'
    exit 1
}

# 5. precompile (offered, never assumed)
Step 5 'First launch'
$remember = Join-Path $root 'game-path.txt'
$game = $null
if (Test-Path $remember) { $game = (Get-Content $remember -Raw | ConvertFrom-Json).folder }

$doPre = $false
if ($Precompile) { $doPre = $true }
elseif (-not $NoPrecompile -and -not $NoLaunch) {
    Write-Host '  Precompiling now makes the first launch instant instead of a few minutes.'
    Write-Host '  It runs once and takes about 10-30 minutes, mostly GPU.'
    $ans = Read-Host '  Precompile pipelines now? [y/N]'
    if ($ans -match '^(y|yes)$') { $doPre = $true }
}

if ($doPre -and $game) {
    Write-Host '  precompiling (a PROGRESS counter runs; Ctrl+C stops it and the work so far is kept)...'
    $exe = Join-Path $root 'vodka.exe'
    if (Test-Path (Join-Path $root 'fsr\amd_fidelityfx_loader_dx12.dll')) { $env:LARP_FSR_PATH = Join-Path $root 'fsr' }
    Push-Location $root
    try { & $exe prepare-shaders --pipelines $game } finally { Pop-Location }
    if ($LASTEXITCODE -eq 0) { Write-Host '  ok   pipelines warmed' -ForegroundColor Green }
    else { Write-Host '  precompile did not finish - the game still runs, its first launch is just slower' -ForegroundColor Yellow }
} elseif ($doPre) {
    Write-Host '  no game folder imported, so nothing to precompile' -ForegroundColor Yellow
} else {
    Write-Host '  skipped - the first launch will compile pipelines itself'
    Write-Host '  (run .\scripts\install.ps1 -Precompile later to do it ahead of time)'
}

# 6. play
Write-Host ''
Write-Host 'Ready.' -ForegroundColor Green
if ($NoLaunch) {
    Write-Host 'Start it with:  .\Run-Pascal.cmd'
    exit 0
}
if ($doPre -and $game) { Write-Host 'Starting the game...' -ForegroundColor Cyan } else { Write-Host 'Starting the game (first launch compiles pipelines, once)...' -ForegroundColor Cyan }
Start-Process -FilePath 'cmd.exe' -ArgumentList '/c', (Join-Path $root 'Run-Pascal.cmd') -WorkingDirectory $root
exit 0
