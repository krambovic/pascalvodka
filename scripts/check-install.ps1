# Checks a PascalVodka install and says exactly what is missing.
# Use -PortableOnly on a freshly extracted ZIP. The default checks the FSR
# install used by Run-Pascal.cmd. Neither mode downloads or starts anything.
[CmdletBinding(DefaultParameterSetName = 'Install')]
param(
    [Parameter(ParameterSetName = 'Install', Position = 0)][string]$GameExe = '',
    [Parameter(ParameterSetName = 'Portable', Mandatory)][switch]$PortableOnly
)

$ErrorActionPreference = 'SilentlyContinue'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$ok = 0; $bad = 0

function Pass([string]$m) { Write-Host ("  [ok]   " + $m) -ForegroundColor Green; $script:ok++ }
function Fail([string]$m, [string]$fix) { Write-Host ("  [MISS] " + $m) -ForegroundColor Red; Write-Host ("         fix: " + $fix) -ForegroundColor Yellow; $script:bad++ }
function Info([string]$m) { Write-Host ("  [info] " + $m) -ForegroundColor Cyan }

Write-Host ""
Write-Host "PascalVodka install check - $root" -ForegroundColor White
Write-Host ""

# 1. the layer
if (Test-Path -LiteralPath (Join-Path $root 'vodka.exe') -PathType Leaf) { Pass 'vodka.exe' } else { Fail 'vodka.exe' 'extract the release ZIP again' }

# 2. the mesh proxy: it must be BESIDE vodka.exe - the layer loads it by that path
$proxy = Join-Path $root 'd3d12.dll'
if (Test-Path -LiteralPath $proxy -PathType Leaf) {
    $len = (Get-Item -LiteralPath $proxy).Length
    if (-not $len) { Fail 'd3d12.dll (empty or unavailable mesh proxy)' 're-extract the release ZIP' }
    elseif ($len -eq 698880) { Pass ("d3d12.dll (mesh proxy, " + $len + " bytes)") }
    else { Info ("d3d12.dll is " + $len + " bytes, expected 698880 - probably a different pack version") }
} else {
    Fail 'd3d12.dll beside vodka.exe (mesh-shader proxy)' 're-extract the release ZIP; without it the world renders almost empty'
}

# 3. the proxy beside vodka.exe looks for the converter in its own tools\ folder.
$converter = 'tools\meshemu-conv.exe'
if (Test-Path -LiteralPath (Join-Path $root $converter) -PathType Leaf) {
    Pass "converter: $converter"
} else {
    Fail $converter 're-extract the release ZIP so tools\ is beside d3d12.dll'
}

# 4. the indirect-light stand-in: without it interiors are dark
if (Test-Path -LiteralPath (Join-Path $root 'ambient-live.txt') -PathType Leaf) { Pass 'ambient-live.txt (indirect light)' }
else { Fail 'ambient-live.txt' 're-extract the release ZIP, or copy ambient-live-defaut.txt to ambient-live.txt' }

# The portable files must stand on their own, regardless of this PC's
# system runtime, environment overrides or imported game folder.
if ($PortableOnly) {
    foreach ($file in 'vodka-launcher.exe', 'D3D12\D3D12Core.dll', 'tools\dxcompiler.dll',
        'Run-Pascal.cmd', 'Install.cmd', 'scripts\install.ps1', 'scripts\get-runtimes.ps1', 'scripts\import-game.ps1') {
        if (Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf) { Pass $file }
        else { Fail $file 're-extract the release ZIP' }
    }
    # Stock MeshEmu ZIPs always have top-level replacements. A nested
    # driver variant alone is not enough. Check layout, not bytecode.
    $dir = Get-Item -LiteralPath (Join-Path $root 'shader-replace') -Force
    $shader = if ($dir -and $dir.PSIsContainer -and -not ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Get-ChildItem -LiteralPath $dir.FullName -File -Filter '*.dxil' -Force |
            Where-Object {
                $_.Extension -eq '.dxil' -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -and $_.Length -gt 0
            } | Select-Object -First 1
    }
    if ($shader) { Pass 'shader-replace\*.dxil' }
    else { Fail 'shader-replace\*.dxil (no non-empty local file)' 're-extract the release ZIP' }

    Info 'FSR is installed separately. Run without -PortableOnly to check the FSR installation.'
    if ($bad) {
        Write-Host "$bad portable file(s) missing." -ForegroundColor Yellow
        exit 1
    }
    Write-Host 'Portable file checks passed. Launch readiness was not checked.' -ForegroundColor White
    exit 0
}

# 5. The Balanced preset uses the FSR upscaler, not frame generation.
foreach ($file in 'fsr\amd_fidelityfx_loader_dx12.dll', 'fsr\amd_fidelityfx_upscaler_dx12.dll') {
    if (Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf) { Pass $file }
    else { Fail $file '.\scripts\get-runtimes.ps1 -Components FSR' }
}

# 6. the D3D12 runtime. The layer needs enhanced barriers (D3D12_OPTIONS12); the
#    shipped Agility runtime provides them on Windows 10 1909+, the system runtime
#    only on Windows 11 24H2+.
$osBuild = [Environment]::OSVersion.Version.Build
$agility = Join-Path $root 'D3D12\D3D12Core.dll'
$system = Join-Path $env:SystemRoot 'System32\D3D12Core.dll'
$agilityOff = ($env:LARP_AGILITY -eq '0')
if ((Test-Path -LiteralPath $agility -PathType Leaf) -and -not $agilityOff) {
    $v = (Get-Item -LiteralPath $agility).VersionInfo.FileVersion
    Pass ("D3D12 runtime: Agility " + $v + " (Windows build " + $osBuild + ")")
} elseif ($osBuild -ge 26100) {
    $v = if (Test-Path $system) { (Get-Item $system).VersionInfo.FileVersion } else { '?' }
    Pass ("D3D12 runtime: Windows' own, " + $v + " (build " + $osBuild + ")")
} elseif (Test-Path -LiteralPath $agility -PathType Leaf) {
    Fail 'D3D12 runtime: LARP_AGILITY=0 on a Windows build without enhanced barriers' 'unset LARP_AGILITY so the shipped Agility runtime is used, or move to Windows 11 24H2+'
} else {
    Fail ("D3D12 runtime: Windows build " + $osBuild + " has no enhanced barriers") 're-extract the ZIP so D3D12\ ships, or move to Windows 11 24H2+'
}

# 8. the game
$useImportedFolder = $false
if (-not $GameExe) { $GameExe = $env:PASCALVODKA_GAME }
if (-not $GameExe) {
    $remember = Join-Path $root 'game-path.txt'
    if (Test-Path -LiteralPath $remember -PathType Leaf) {
        $saved = Get-Content -LiteralPath $remember -Raw | ConvertFrom-Json
        $GameExe = $saved.exe
        # With no arguments Run-Pascal.cmd uses the saved folder, not the
        # checked exe field or this script's argument/environment overrides.
        if ($saved.folder -is [string] -and $saved.folder -and $saved.exe -is [string]) {
            $fromFolder = $saved.folder.Replace('/', '\').TrimEnd('\') + '\game_scarlett_master.exe'
            $useImportedFolder = $GameExe.Replace('/', '\').Equals($fromFolder, [StringComparison]::OrdinalIgnoreCase)
        }
    }
}
if ($GameExe) {
    if (Test-Path -LiteralPath $GameExe -PathType Leaf) { Pass ("game: " + $GameExe) }
    else { Fail ("game not found: " + $GameExe) 'pass the full path to game_scarlett_master.exe' }
} else {
    Info 'game path not given - pass it as the first argument to check it too'
}

# 9. how to launch
Write-Host ""
if ($bad -eq 0) {
    if ($useImportedFolder) {
        Write-Host "All checks passed. Start it with:" -ForegroundColor White
        Write-Host "  .\Run-Pascal.cmd          (uses the imported folder)"
        Write-Host "  .\Install.cmd             (does everything, then starts it)"
    } elseif ($GameExe) {
        Write-Host 'Installation file checks passed. Game file found at the checked path.' -ForegroundColor White
    } else {
        Write-Host 'Installation file checks passed. Game path was not checked.' -ForegroundColor White
    }
} else {
    Write-Host ("$bad thing(s) missing. Fix those above, then run this again.") -ForegroundColor Yellow
    exit 1
}
Write-Host ""
exit 0
