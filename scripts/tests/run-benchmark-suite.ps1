<#
.SYNOPSIS
Run the offline benchmark regressions on Windows PowerShell, PowerShell 7
and Python. It does not replace the game, launcher or release test suites.
#>
[CmdletBinding()]
param([string]$Python = 'python')
Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'
if (Test-Path Variable:PSNativeCommandUseErrorActionPreference) {
    $PSNativeCommandUseErrorActionPreference = $false
}

$cases = @(
    'test-bench.ps1'
    'test-companion.ps1'
    'test-play-boundaries.ps1'
    'test-bench-timing.ps1'
    'test-route-draw-filter.ps1'
    'test-fg-history.ps1'
    'test-exact-windows.ps1'
)
$errors = [Collections.Generic.List[string]]::new()

foreach ($shell in @('powershell.exe', 'pwsh.exe')) {
    $exe = Get-Command $shell -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (!$exe) { $errors.Add("Missing $shell"); continue }
    Write-Host "=== $shell ==="
    foreach ($case in $cases) {
        $path = Join-Path $PSScriptRoot $case
        if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
            $errors.Add("Missing $case")
            continue
        }
        try {
            $global:LASTEXITCODE = $null
            & $exe.Source -NoProfile -NonInteractive -File $path
            if ($null -eq $LASTEXITCODE -or $LASTEXITCODE -ne 0) { $errors.Add("$shell / $case exited $LASTEXITCODE") }
        } catch { $errors.Add($shell + ' / ' + $case + ': ' + $_.Exception.Message) }
    }
}

$pythonExe = Get-Command $Python -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if (!$pythonExe) {
    $errors.Add("Missing Python interpreter: $Python")
} else {
    Write-Host '=== Python unit tests ==='
    # Keep an explicit list: missing modules must fail, and new scripts are
    # not run merely because they happen to have a test-like filename.
    $modules = @(
        'test_frame_report.py'
        'test_frame_timing_validation.py'
        'test_frame_window_rates.py'
        'test_play_boundaries.py'
        'test_portable_report.py'
        'test_route_draw_filter.py'
    )
    foreach ($module in $modules) {
        if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $module) -PathType Leaf)) {
            $errors.Add("Missing $module")
            continue
        }
        try {
            $global:LASTEXITCODE = $null
            & $pythonExe.Source -I -B -m unittest discover -s $PSScriptRoot -p $module
            if ($null -eq $LASTEXITCODE -or $LASTEXITCODE -ne 0) { $errors.Add("Python / $module exited $LASTEXITCODE") }
        } catch { $errors.Add('Python / ' + $module + ': ' + $_.Exception.Message) }
    }
}
if ($errors.Count) { throw ('Offline tests failed: ' + ($errors -join '; ')) }
Write-Host 'All offline benchmark and Python tests passed.'
