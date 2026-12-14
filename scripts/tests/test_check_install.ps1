# Exercise only the file checker. The placeholder binaries are never run.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$root = Join-Path $temp ('vodka-check-[test]-' + [guid]::NewGuid().ToString('N'))
$checker = Join-Path $root 'scripts\check-install.ps1'
$previousGame = $env:PASCALVODKA_GAME
$previousAgility = $env:LARP_AGILITY

function Add-File([string]$name) {
    $path = Join-Path $root $name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, 'fixture')
}

function Assert-Check([int]$code, [string]$summary, [switch]$PortableOnly, [string]$GameExe) {
    $options = @{}
    if ($PortableOnly) { $options.PortableOnly = $true }
    if ($GameExe) { $options.GameExe = $GameExe }
    $output = & $checker @options 6>&1
    $actual = $LASTEXITCODE
    $message = $output -join [Environment]::NewLine
    if ($actual -ne $code -or -not $message.Contains($summary) -or
        ($code -eq 0 -and $message.Contains('[MISS]')) -or
        (($PortableOnly -or $code) -and $message.Contains('Start it with:'))) {
        throw "Expected code $code and '$summary', got $actual : $message"
    }
}

try {
    foreach ($name in 'vodka.exe', 'vodka-launcher.exe', 'd3d12.dll', 'D3D12\D3D12Core.dll',
        'tools\meshemu-conv.exe', 'tools\dxcompiler.dll', 'ambient-live.txt', 'Run-Pascal.cmd',
        'Install.cmd', 'scripts\install.ps1', 'scripts\get-runtimes.ps1', 'scripts\import-game.ps1') {
        Add-File $name
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\check-install.ps1') -Destination $checker
    $env:PASCALVODKA_GAME = Join-Path $root 'not-imported.exe'
    $env:LARP_AGILITY = '0'
    # A missing replacement folder, a driver variant alone, or a zero-byte
    # root entry must not pass the stock ZIP check.
    $missingShader = '[MISS] shader-replace\*.dxil'
    Assert-Check 1 $missingShader -PortableOnly
    Add-File 'shader-replace\nvidia-od\variant.compute.dxil'
    Assert-Check 1 $missingShader -PortableOnly
    $shader = 'shader-replace\fixture.compute.dxil'
    [IO.File]::WriteAllText((Join-Path $root $shader), '')
    Assert-Check 1 $missingShader -PortableOnly
    Add-File $shader
    Assert-Check 0 'Portable file checks passed' -PortableOnly
    try {
        & $checker -PortableOnly -GameExe $env:PASCALVODKA_GAME 6>&1 | Out-Null
        throw 'Portable and installation options should be mutually exclusive.'
    } catch [System.Management.Automation.ParameterBindingException] {}

    Remove-Item -LiteralPath (Join-Path $root 'D3D12\D3D12Core.dll')
    Assert-Check 1 '1 portable file(s) missing' -PortableOnly
    Add-File 'D3D12\D3D12Core.dll'
    $env:LARP_AGILITY = '1'
    $env:PASCALVODKA_GAME = $null
    Assert-Check 1 '2 thing(s) missing'
    Add-File 'fsr\amd_fidelityfx_loader_dx12.dll'
    Assert-Check 1 '[MISS] fsr\amd_fidelityfx_upscaler_dx12.dll'
    Add-File 'fsr\amd_fidelityfx_upscaler_dx12.dll'
    # Full mode still checks the installation, not the stock ZIP layout.
    Remove-Item -LiteralPath (Join-Path $root $shader)
    Assert-Check 0 'All checks passed'
    Add-File $shader
    # A truncated proxy is not merely a different pack version.
    [IO.File]::WriteAllText((Join-Path $root 'd3d12.dll'), '')
    Assert-Check 1 '[MISS] d3d12.dll (empty or unavailable mesh proxy)' -PortableOnly
    Assert-Check 1 '[MISS] d3d12.dll (empty or unavailable mesh proxy)'
    Add-File 'd3d12.dll'
    Assert-Check 0 'probably a different pack version' -PortableOnly
    Assert-Check 1 'game not found:' -GameExe (Join-Path $root 'missing.exe')
    Remove-Item -LiteralPath (Join-Path $root 'tools\meshemu-conv.exe')
    Assert-Check 1 '[MISS] tools\meshemu-conv.exe' -PortableOnly
    Assert-Check 1 '[MISS] tools\meshemu-conv.exe'
    Write-Host 'Install checker: 15 cases passed.'
} finally {
    $env:PASCALVODKA_GAME = $previousGame
    $env:LARP_AGILITY = $previousAgility
    if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
