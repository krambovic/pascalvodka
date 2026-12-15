# Imports a game folder into this package: checks it, then remembers it.
#   powershell -ExecutionPolicy Bypass -File .\scripts\import-game.ps1 "F:\Games\YourGameFolder"
# Afterwards Run-Pascal.cmd and check-install.ps1 need no arguments.
param(
    [string]$GameFolder,
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$remember = Join-Path $root 'game-path.txt'
$exeName = 'game_scarlett_master.exe'

if (-not $GameFolder) {
    if ((Test-Path -LiteralPath $remember -PathType Leaf) -and -not $Force) {
        try {
            $savedJson = (Get-Content -LiteralPath $remember -Raw -ErrorAction Stop).Trim()
            if (-not $savedJson.StartsWith('{')) { throw 'Expected a JSON object.' }
            $saved = ConvertFrom-Json -InputObject $savedJson -ErrorAction Stop
            if ($saved -is [array] -or $saved.folder -isnot [string] -or [string]::IsNullOrWhiteSpace($saved.folder)) {
                throw 'Expected a non-empty folder string.'
            }
            $GameFolder = $saved.folder
        } catch {
            Write-Host 'Could not read the remembered game folder. Run import-game.ps1 again with -GameFolder.' -ForegroundColor Red
            exit 1
        }
        Write-Host ("Using the folder already imported: " + $GameFolder) -ForegroundColor Cyan
    } else {
        $GameFolder = (Read-Host 'Path to the game folder (the one holding game_scarlett_master.exe)').Trim('"')
    }
}

if (-not $GameFolder) { Write-Host 'No folder given.' -ForegroundColor Red; exit 1 }
$GameFolder = $GameFolder.TrimEnd('\')

if (-not (Test-Path -LiteralPath $GameFolder -PathType Container)) {
    Write-Host ("Not a folder: " + $GameFolder) -ForegroundColor Red
    exit 1
}

$exe = Join-Path $GameFolder $exeName
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    Write-Host ("No " + $exeName + " in " + $GameFolder) -ForegroundColor Red
    $found = Get-ChildItem -LiteralPath $GameFolder -Filter '*.exe' -File -ErrorAction SilentlyContinue |
        Select-Object -First 8 -ExpandProperty Name
    if ($found) { Write-Host ("Executables there: " + ($found -join ', ')) -ForegroundColor Yellow }
    Write-Host 'Point this at the folder that holds the game executable, not its parent.' -ForegroundColor Yellow
    exit 1
}

# The title's own data folders, so an empty or wrong folder is caught now rather than at launch.
$dataDirs = @(Get-ChildItem -LiteralPath $GameFolder -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^(data|content|package|packages|cache)$' })
if ($dataDirs.Count -eq 0) {
    Write-Host 'Warning: no data\content folder beside the executable - is this the full game install?' -ForegroundColor Yellow
}

$size = (Get-Item -LiteralPath $exe).Length
$set = [pscustomobject]@{
    imported = (Get-Date).ToString('o')
    folder   = $GameFolder
    exe      = $exe
    exeBytes = $size
}
$set | ConvertTo-Json | Set-Content -LiteralPath $remember -Encoding UTF8

Write-Host ''
Write-Host 'Imported.' -ForegroundColor Green
Write-Host ('  folder : ' + $GameFolder)
Write-Host ('  exe    : ' + $exe + '  (' + [math]::Round($size/1MB,1) + ' MB)')
Write-Host ('  saved  : ' + $remember)
Write-Host ''
Write-Host 'Next:'
Write-Host '  .\scripts\check-install.ps1     (no arguments needed now)'
Write-Host '  .\Run-Pascal.cmd                (no arguments needed now)'
Write-Host ''
exit 0
