# Windows PowerShell 5.1 and pwsh: synthetic logs only. No installation or GPU required.
$ErrorActionPreference = 'Stop'
$bench = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\bench.ps1')).ProviderPath
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka bench [test] ' + [guid]::NewGuid().ToString('N'))
$reports = Join-Path $root 'reports'
$checks = 0

function Start-Process { throw 'Unexpected process launch in offline bench.' }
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

function New-Window([int[]]$Us, [int]$Draws, [int]$Shown, [switch]$SummaryOnly) {
    $sum = [long](($Us | Measure-Object -Sum).Sum)
    if (!$SummaryOnly) { "frame sample shown=$Shown intervals_us=[$($Us -join ', ')]" }
    "times between presents over $($Us.Count) frames: shortest 10.0 ms; total interval $sum us"
    # The rounded headline is intentionally different from the interval-derived rate.
    "host: 16.7 fps, 60.0 ms/frame (1.0 ms preparing; 12.0 ms on the GPU; 0.1 ms copying back), $Draws draws/frame"
}
function New-Log([string]$Name, [string[]]$Lines) {
    $file = Join-Path $root $Name
    $stream = [IO.File]::Open($file, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes(($Lines -join [Environment]::NewLine))
        $stream.Write($bytes, 0, $bytes.Length)
    } finally { $stream.Dispose() }
    $file
}
function Fingerprint([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash + ':' + [IO.File]::GetLastWriteTimeUtc($Path).Ticks
}

[void](New-Item -ItemType Directory -Path $root)
try {
    [void][IO.Directory]::CreateDirectory($reports)
    $log = New-Log 'launcher.log' @(
        "[launcher] Play $([char]0x2022) synthetic.exe"
        'max_render=1114x626 max_upscale=1920x1080'
        'MVFG frame generation: on, 1 generated to each frame of the title (2x)'
        # One thresholded hitch must not replace the complete distribution.
        'hitch: frame interval exceeded threshold dt_ms=110.0 present_ms=1.5 dlssfg_ms=0.0 prep_ms=2.0 gpu_wait_ms=0.0 draws=4000'
        New-Window ((@(10000) * 99) + 110000) 4000 200 | ForEach-Object { "[stderr] 2026-12-14T10:10:05.000000Z  INFO larp_gpu::$_" }
        '[launcher] Play finished'
        "[launcher] Play $([char]0x2022) synthetic.exe"
        'max_render=960x544 max_upscale=1920x1080'
        'frame generation off at the start'
        New-Window (@(50000) * 20) 5 20       # menu before the route
        New-Window (@(50000) * 20) 1700 20    # warm-up
        New-Window (@(20000) * 50) 2000 50
        New-Window (@(40000) * 25) 5 25       # keep the dip inside the route
        New-Window (@(50000) * 20) 1800 20    # after the requested end
        '[launcher] Play finished'
    )
    $before = Fingerprint $log
    $all = @{ Warmup = 0; Seconds = 0; MinDraws = 0 }
    $a = & $bench -AnalyzeLog $log -Run 1 -Tag A -ReportDir $reports @all
    Check $a.rawCoverage 'full' 'raw coverage'
    Check $a.generation 'MVFG 2x' 'active generation'
    Check $a.frames 100 'base frames'
    Check $a.seconds 1.1 'duration'
    Check $a.prepMs $null 'thresholded hitch is not a full split'
    Check $a.baseFps 90.91 'frames / time, not reciprocal median'
    Check $a.shownFps 181.82 'display rate'
    Check $a.onePercentLow 9.09 'slowest one percent'
    Check $a.maxMs 110 'worst frame'
    foreach ($metric in 'p50ms', 'p95ms', 'p99ms') { Check $a.$metric 10 $metric }

    # The same tag never replaces an existing report, even in a tight loop.
    $files = @(Get-ChildItem -LiteralPath $reports -File -Filter '*.json')
    Check $files.Count 1 'first report'
    $first = $files[0].FullName
    $digest = Fingerprint $first
    $null = & $bench -AnalyzeLog $log -Run 1 -Tag A -ReportDir $reports @all
    Check @(Get-ChildItem -LiteralPath $reports -File -Filter '*.json').Count 2 'repeated tag'
    Check (Fingerprint $first) $digest 'first report unchanged'

    $b = & $bench -AnalyzeLog $log -Tag B -Warmup 1 -Seconds 2 -MinDraws 500 -ReportDir $reports
    Check $b.generation 'off' 'latest run'
    Check $b.windows 2 'contiguous route'
    Check $b.frames 75 'no draw-based cherry-picking'
    Check $b.drawsMin 5 'low draw window retained'
    Check $b.baseFps 37.5 'measured time bounds'
    Check $b.onePercentLow $null 'fewer than 100 frames'
    $comparison = & $bench -Compare A,B -ReportDir $reports 3>$null
    Check $comparison.baseline.tag 'A' 'baseline tag'
    Check $comparison.candidate.tag 'B' 'candidate tag'
    Check ([math]::Round($comparison.delta.baseFps, 2)) -53.41 'signed candidate minus baseline'
    foreach ($reason in 'render', 'generation', 'windows', 'draws') {
        Check (($comparison.warnings -join ' ') -match $reason) $true "warning: $reason"
    }
    Reject { & $bench -AnalyzeLog $log -Warmup 0 -Seconds 60 } 'Not enough time'
    Reject { & $bench -AnalyzeLog $log -Warmup 0 -Seconds 0 -MinDraws 10000 } 'No complete measurement windows'
    Check (Fingerprint $log) $before 'launcher log unchanged'

    # Selection is by complete windows, not by second-truncated log timestamps.
    # Even adjacent reports flushed in the same second must stay separate.
    $bounds = New-Log 'larp-bounds.log' @(
        New-Window @(1000000) 1500 1 | ForEach-Object { "[stderr] 2026-12-14T10:10:05.100Z INFO larp_gpu::$_" }
        New-Window (@(50000) * 40) 1500 40 | ForEach-Object { "[stderr] 2026-12-14T10:10:05.950Z INFO larp_gpu::$_" }
        New-Window @(400000) 1500 1 | ForEach-Object { "[stderr] 2026-12-14T10:10:06.350Z INFO larp_gpu::$_" }
    )
    $bounded = & $bench -AnalyzeLog $bounds -Warmup 1 -Seconds 2
    Check $bounded.windows 1 'exactly one whole window'
    Check $bounded.frames 40 'no adjacent slow frames'
    Check $bounded.seconds 2 'two seconds measured'
    Check $bounded.baseFps 20 'selected rate'
    Check $bounded.maxMs 50 'neither warmup nor trailing pause'

    # Full elapsed time, only partial interval coverage. Do not silently use the easy half.
    $partial = New-Log 'larp-partial.log' @(
        New-Window (@(10000) * 100) 1002 100
        New-Window (@(30000) * 100) 1003 100 -SummaryOnly
    )
    $c = & $bench -AnalyzeLog $partial -Tag C -ReportDir $reports @all
    Check $c.frames 200 'summary included'
    Check $c.baseFps 50 'weighted elapsed time'
    Check $c.rawCoverage 'incomplete' 'partial distribution'
    foreach ($metric in 'p50ms', 'p95ms', 'p99ms', 'maxMs', 'onePercentLow') {
        Check $c.$metric $null "unavailable: $metric"
    }
    $mixed = & $bench -Compare 'B,C' -ReportDir $reports 3>$null
    Check $mixed.delta.draws 0 'equal mean draws'
    Check (($mixed.warnings -join ' ') -match 'draws') $true 'different draw ranges despite equal means'
    Check (($mixed.warnings -join ' ') -match 'coverage') $true 'coverage mismatch'
    Check $mixed.delta.p95ms $null 'no delta for missing percentile'

    # A complete rounded series is a fallback, not a second set of frames.
    $rounded = New-Log 'larp-rounded.log' @(
        'hitch: frame interval exceeded threshold dt_ms=10.0 prep_ms=2.0 gpu_wait_ms=0.0'
        'hitch: frame interval exceeded threshold dt_ms=30.0 prep_ms=4.0 gpu_wait_ms=1.0'
        New-Window @(10000, 30000) 1400 2 -SummaryOnly
        'frame sample shown=1 intervals_us=[900000]'  # no host line to close it
    )
    $fallback = & $bench -AnalyzeLog $rounded @all
    Check $fallback.rawCoverage 'rounded-hitch' 'all hitch records accounted for'
    Check $fallback.frames 2 'ignore truncated tail'
    Check $fallback.p95ms 30 'rounded p95'
    Check $fallback.prepMs 3 'mean prep time'
    Check $fallback.gpuWaitMs 0.5 'mean time waiting on GPU'
    Check $fallback.shownFps $null 'no inferred display rate'

    $conflict = New-Log 'larp-mismatch.log' @(
        'frame sample shown=2 intervals_us=[10000, 30000]'
        New-Window @(40000, 40000) 1400 2 -SummaryOnly
    )
    $mismatch = & $bench -AnalyzeLog $conflict @all
    Check $mismatch.baseFps 25 'summary used when durations disagree'
    Check $mismatch.p95ms $null 'untrusted distribution rejected'
    Check $mismatch.shownFps $null 'unmatched counter rejected'

    $gap = New-Log 'larp-incomplete.log' @(
        New-Window (@(10000) * 100) 4000 100
        'host: 20.0 fps, 50.0 ms/frame (1.0 ms preparing; 12.0 ms on the GPU; 0.1 ms copying back), 4000 draws/frame'
    )
    Reject { & $bench -AnalyzeLog $gap @all } 'Missing complete frame timing'
    Reject { & $bench -AnalyzeLog $log -Tag '../escape' -ReportDir $reports @all } 'alphanumeric tag'
    Check @(Get-ChildItem -LiteralPath $reports -File).Count 4 'compare and failures do not write'
    Check @(Get-ChildItem -LiteralPath $root -File).Count 6 'no reports beside the inputs'
} finally {
    # No recursive removal. Only disposable fixture files and generated JSON reports.
    foreach ($dir in $reports, $root) {
        if ((Test-Path -LiteralPath $dir) -and (Resolve-Path -LiteralPath $dir).ProviderPath -eq $dir -and
            $dir.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
            $mask = if ($dir -eq $reports) { '*.json' } else { '*.log' }
            Get-ChildItem -LiteralPath $dir -File -Filter $mask | ForEach-Object { Remove-Item -LiteralPath $_.FullName }
            [IO.Directory]::Delete($dir)
        }
    }
}
Write-Host "Offline benchmark: $checks checks passed."
