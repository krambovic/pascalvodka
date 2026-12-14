# Exercise only the file checker. The placeholder binaries are never run.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$root = Join-Path $temp ('vodka check [test] ' + [char]0x0416 + [guid]::NewGuid().ToString('N'))
$checker = Join-Path $root 'scripts\check-install.ps1'
$previousGame = $env:PASCALVODKA_GAME
$previousAgility = $env:LARP_AGILITY

function Add-File([string]$name) {
    $path = Join-Path $root $name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, 'fixture')
}

function Assert-Check([int]$code, [string]$summary, [switch]$PortableOnly, [string]$GameExe, [switch]$Imported) {
    $options = @{}
    if ($PortableOnly) { $options.PortableOnly = $true }
    if ($GameExe) { $options.GameExe = $GameExe }
    $output = & $checker @options 6>&1
    $actual = $LASTEXITCODE
    $message = $output -join [Environment]::NewLine
    if ($actual -ne $code -or -not $message.Contains($summary) -or
        ($code -eq 0 -and $message.Contains('[MISS]')) -or
        $message.Contains('Start it with:') -ne $Imported.IsPresent -or
        $message.Contains('.\Run-Pascal.cmd') -ne $Imported.IsPresent -or
        $message.Contains('.\Install.cmd') -ne $Imported.IsPresent) {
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
    # Model a redirected shader root without creating a real junction.
    # Refusal alone is insufficient: never enumerate the redirected folder.
    & {
        $shaderDir = Join-Path $root 'shader-replace'
        $probe = @{ Inspected = 0; Listed = 0 }
        function Get-Item([string]$LiteralPath, [switch]$Force) {
            if ($LiteralPath -eq $shaderDir) {
                $probe.Inspected++
                return [pscustomobject]@{
                    FullName = $shaderDir
                    PSIsContainer = $true
                    Attributes = [IO.FileAttributes]::Directory -bor [IO.FileAttributes]::ReparsePoint
                }
            }
            Microsoft.PowerShell.Management\Get-Item @PSBoundParameters
        }
        function Get-ChildItem { $probe.Listed++ }
        Assert-Check 1 $missingShader -PortableOnly
        if (!$probe.Inspected -or $probe.Listed) { throw 'Expected a metadata-only refusal of the shader root.' }
    }
    # Outside the probe, the same regular directory and nonempty DXIL pass.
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
    Assert-Check 0 'Installation file checks passed. Game path was not checked.'
    Add-File $shader

    # Only a matching saved folder supports the no-argument launch hint.
    Add-File 'placeholder\game_scarlett_master.exe'
    $game = Join-Path $root 'placeholder\game_scarlett_master.exe'
    $remember = Join-Path $root 'game-path.txt'
    $checked = 'Installation file checks passed. Game file found at the checked path.'
    $saved = @{ folder = $root; exe = $game }
    $saved | ConvertTo-Json | Set-Content -LiteralPath $remember -Encoding UTF8
    Assert-Check 0 $checked
    $saved.folder = Join-Path $root 'placeholder'
    $saved | ConvertTo-Json | Set-Content -LiteralPath $remember -Encoding UTF8
    Assert-Check 0 'All checks passed. Start it with:' -Imported
    $env:PASCALVODKA_GAME = $game
    Assert-Check 0 $checked
    $env:PASCALVODKA_GAME = Join-Path $root 'missing-override.exe'
    Assert-Check 0 $checked -GameExe $game
    $env:PASCALVODKA_GAME = $null
    Remove-Item -LiteralPath $remember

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
    Write-Host 'Install checker: 20 cases passed.'
} finally {
    $env:PASCALVODKA_GAME = $previousGame
    $env:LARP_AGILITY = $previousAgility
    if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $root -Recurse -Force
    }
}
