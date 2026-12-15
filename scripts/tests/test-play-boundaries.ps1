# Windows PowerShell 5.1 and pwsh. Synthetic UTF-8 launcher lifecycle; no runtime.
$ErrorActionPreference = 'Stop'
$bench = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\bench.ps1')).ProviderPath
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka-play-' + [guid]::NewGuid().ToString('N'))
$checks = 0
$all = @{ Warmup = 0; Seconds = 0; MinDraws = 0 }

function Check($Actual, $Expected, [string]$Label) {
    if ($Expected -cne $Actual) { throw "$Label expected <$Expected>, got <$Actual>" }
    $script:checks++
}
function Reject([scriptblock]$Action, [string]$Reason) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw }
        $script:checks++
        return
    }
    throw "Expected an error matching: $Reason"
}
function Fixture([string[]]$Lines) {
    $file = Join-Path $root ([guid]::NewGuid().ToString('N') + '.log')
    [IO.File]::WriteAllLines($file, $Lines, [Text.UTF8Encoding]::new($true))
    $file
}

$bullet = [char]0x2022
$start = "[launcher] Play $bullet Apps [local]/$([char]0x0438).exe"
$first = @('times between presents over 55 frames: median 50.0; total interval 5000000 us',
           'host: 10.1 fps, 99.0 ms/frame, 4000 draws/frame')
$second = @('times between presents over 101 frames: median 40.0; total interval 5000000 us',
            'host: 19.1 fps, 52.3 ms/frame, 4001 draws/frame')
$ends = @(
    'Play finished', 'Game stopped', 'Play ended unexpectedly',
    'Play ended with exit code 101 (0x00000065)',
    'Play stopped on an internal VODKA error (0xc0000409): panicked at src/example.rs:1:2.',
    'Play stopped on an error the game or a graphics component did not handle (0xE06D7363)',
    "Prepare Shaders $bullet test.exe", "NVIDIA Shader Profile $bullet test.exe"
)
[void][IO.Directory]::CreateDirectory($root)
try {
    foreach ($suffix in $ends) {
        $stop = "[launcher] $suffix"
        $one = Fixture (@($start) + $first + @($stop))
        $last = & $bench -AnalyzeLog $one @all
        Check $last.run 1 $suffix
        Check $last.frames 55 $suffix
        Reject { & $bench -AnalyzeLog $one -Run 2 @all } 'not found'
        # Out-of-session host lines are not part of either run.
        $log = Fixture (@($start) + $first + @($stop) + $second + @($start) + $second)
        $a = & $bench -AnalyzeLog $log -Run 1 @all
        $b = & $bench -AnalyzeLog $log -Run 2 @all
        $c = & $bench -AnalyzeLog $log @all
        Check $a.frames 55 $suffix
        Check $b.frames 101 $suffix
        Check $c.frames 101 $suffix
        Check $c.run 2 $suffix
        Reject { & $bench -AnalyzeLog $log -Run 3 @all } 'not found'
        $footerOnly = Fixture ($first + @($stop))
        Reject { & $bench -AnalyzeLog $footerOnly @all } 'Incomplete launcher log'
    }

    $direct = Fixture $first
    Check (& $bench -AnalyzeLog $direct @all).frames 55 'direct log'
    foreach ($marker in @(
        '[launcher] Play synthetic', "[launcher] Play $bullet ", "[launcher] Play $bullet   ",
        '[launcher] Play bullet.exe', "[launcher] Playback $bullet a.exe",
        "[launcher] play $bullet a.exe", '[launcher] unknown wrapper'
    )) {
        $bad = Fixture (@($marker) + $first)
        Reject { & $bench -AnalyzeLog $bad @all } 'Incomplete launcher log'
    }

    $partial = Fixture (@($start, $first[0], '[launcher] Play ended unexpectedly', $start) + $second)
    Reject { & $bench -AnalyzeLog $partial -Run 1 @all } 'No complete measurement windows'
    Check (& $bench -AnalyzeLog $partial @all).run 2 'empty interrupted run keeps its index'
    $esc = [char]27
    $ansi = Fixture (@(
        "$esc[34m$start$esc[0m", "[stderr] $start", "[stdout] $start", "prefix $start",
        '[launcher] Warning: found 1 foreign file(s) in shader-replace',
        '[launcher] NVIDIA driver shader heap profile applied.',
        "[launcher] $($first[1])", $first[0],
        "[stderr] INFO $esc[32mlarp_gpu::host:$esc[0m 10.1 fps, 99.0 ms/frame, 4000 draws/frame",
        "$esc[31m[launcher] Game stopped$esc[0m"
    ) + $second)
    $row = & $bench -AnalyzeLog $ansi @all
    Check $row.run 1 'only a leading marker counts'
    Check $row.frames 55 'out-of-session records ignored'
    Check $row.baseFps 11 'native UTF-8 start and color'
    # formatPlainLog adds clock and source; those rows cannot preserve Play boundaries.
    $copied = Fixture (@("[00:00:00] [launcher] $start") +
        @($first | ForEach-Object { "[00:00:01] [stderr] $_" }) +
        @('[00:00:02] [launcher] [launcher] Game stopped', "[00:00:03] [launcher] $start") +
        @($second | ForEach-Object { "[00:00:04] [stdout] $_" }))
    Reject { & $bench -AnalyzeLog $copied @all } 'Launcher Copy text'
    Reject { & $bench -AnalyzeLog $copied -Run 2 @all } 'Launcher Copy text'
    foreach ($src in 'launcher','stdout','stderr') {
        $mixed = Fixture (@($start) + $first + @("$esc[32m[23:59:59] [$src] message$esc[0m") + $second)
        Reject { & $bench -AnalyzeLog $mixed @all } 'Launcher Copy text'
    }
    $native = Fixture (@('2026-12-14T15:40:53.223643Z  INFO native startup',
        '[24:00:00] [stderr] not a clock', '[00:00:00] [debug] not a launcher source',
        '[stderr] already unwrapped') + $first)
    Check (& $bench -AnalyzeLog $native @all).frames 55 'not a launcher Copy prefix'
} finally {
    if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        foreach ($file in Get-ChildItem -LiteralPath $root -File -Filter '*.log') { [IO.File]::Delete($file.FullName) }
        [IO.Directory]::Delete($root)
    }
}
Write-Host "Play boundaries: $checks checks passed."
