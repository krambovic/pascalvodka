# Tests remembered game paths using disposable fake files. Never starts the title.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetFullPath([IO.Path]::GetTempPath())) ('vodka-import-test-' + [guid]::NewGuid().ToString('N'))
$script:checks = 0

function Assert($condition, [string]$message) {
    if (-not $condition) { throw $message }
    $script:checks++
}
function Check-Exit($script, [int]$expected, [string]$message, [hashtable]$parameters = @{}) {
    $out = & $script @parameters 6>&1
    $code = $LASTEXITCODE
    Assert ($code -eq $expected) "Expected exit $expected, got $code. Output: $out"
    Assert (($out -join [Environment]::NewLine) -match $message) "Missing pattern '$message': $out"
}
function Write-Text($path, $value) {
    [IO.File]::WriteAllText($path, $value, [Text.UTF8Encoding]::new($false))
}

[IO.Directory]::CreateDirectory($root) | Out-Null
try {
    $game = Join-Path $root "Synthetic game's folder 1070"
    $badFolder = Join-Path $root 'wrong folder'
    [IO.Directory]::CreateDirectory($game) | Out-Null
    [IO.Directory]::CreateDirectory($badFolder) | Out-Null
    Write-Text (Join-Path $game 'game_scarlett_master.exe') 'Not an executable; never launch.'

    $package = Join-Path $root 'package'
    $scripts = Join-Path $package 'scripts'
    [IO.Directory]::CreateDirectory($scripts) | Out-Null
    $sourceScripts = Split-Path -Parent $PSScriptRoot
    foreach ($name in @('import-game.ps1','install.ps1')) {
        Copy-Item -LiteralPath (Join-Path $sourceScripts $name) -Destination (Join-Path $scripts $name)
    }
    foreach ($dummy in @('vodka.exe','d3d12.dll','Run-Pascal.cmd','meshemu/tools/meshemu-conv.exe','fsr/amd_fidelityfx_loader_dx12.dll')) {
        $path = Join-Path $package $dummy
        [IO.Directory]::CreateDirectory((Split-Path -Parent $path)) | Out-Null
        Write-Text $path 'Not real; do not execute.'
    }
    Write-Text (Join-Path $scripts 'check-install.ps1') 'exit 0'
    $import = Join-Path $scripts 'import-game.ps1'
    $install = Join-Path $scripts 'install.ps1'
    $saved = Join-Path $package 'game-path.txt'

    Check-Exit $import 0 'Imported' @{ GameFolder = $game }
    Check-Exit $import 0 'Using the folder already imported'
    Assert (((Get-Content -LiteralPath $saved -Raw | ConvertFrom-Json).folder) -ceq $game) 'The remembered folder was corrupted.'

    foreach ($invalid in @('{broken','{}','{"folder":null}','{"folder":42}','{"folder":["x"]}','[{"folder":"x"}]','{"folder":" "}','')) {
        Write-Text $saved $invalid
        Check-Exit $import 1 'Could not read the remembered game folder'
        Assert ([IO.File]::ReadAllText($saved) -ceq $invalid) 'Failed import rewrote input.'
    }

    $valid = @{ folder = $game } | ConvertTo-Json -Compress
    Write-Text $saved $valid
    Check-Exit $install 1 'need attention' @{ GameFolder = $badFolder; NoLaunch = $true; NoPrecompile = $true }
    Assert ([IO.File]::ReadAllText($saved) -ceq $valid) 'Invalid replacement rewrote the previous folder.'
    Check-Exit $install 0 '\bReady\.' @{ NoLaunch = $true; NoPrecompile = $true }
    Write-Text $saved '{broken'
    Check-Exit $install 1 'Could not read the remembered game folder' @{ NoLaunch = $true; NoPrecompile = $true }
    Assert ([IO.File]::ReadAllText($saved) -ceq '{broken') 'Installer rewrote malformed config.'
} finally {
    $actual = (Resolve-Path -LiteralPath $root).ProviderPath
    $parent = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).ProviderPath.TrimEnd([IO.Path]::DirectorySeparatorChar)
    if ($actual -eq $root -and ([IO.Path]::GetDirectoryName($actual)) -eq $parent -and
        ([IO.Path]::GetFileName($actual)) -match '^vodka-import-test-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
Write-Host "Remembered-folder regression: $checks checks passed."
