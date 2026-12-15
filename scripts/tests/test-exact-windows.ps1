# Windows PowerShell 5.1 + pwsh. Only newly-created synthetic fixtures.
[CmdletBinding()]
param([string]$Bench)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3
if (!$PSBoundParameters.ContainsKey('Bench')) { $Bench = Join-Path $PSScriptRoot '..\bench.ps1' }
$Bench = (Resolve-Path -LiteralPath $Bench).ProviderPath
$checks = 0
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka ordinal [test] ' + [guid]::NewGuid().ToString('N'))
$reports = Join-Path $root 'reports'
$inputs = @{}
function Start-Process { throw 'Unexpected process launch in offline bench.' }
function Check($Actual, $Expected, [string]$Label) {
    if ($Expected -cne $Actual) { throw "$Label expected <$Expected>, got <$Actual>" }
    $script:checks++
}
function Reject([scriptblock]$Action, [string]$Reason, [string]$Label) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message -notmatch $Reason) { throw "$Label unexpected error: $($_.Exception.Message)" }
        $script:checks++; return
    }
    throw "$Label expected an error matching: $Reason"
}
function Fingerprint([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash + ':' + [IO.File]::GetLastWriteTimeUtc($Path).Ticks
}
function Fixture([string]$Name,[string[]]$Lines) {
    $file = Join-Path $root "$Name.log"
    $stream = [IO.File]::Open($file, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try {
        $bytes = [Text.Encoding]::UTF8.GetBytes(($Lines -join [Environment]::NewLine))
        $stream.Write($bytes, 0, $bytes.Length)
    } finally { $stream.Dispose() }
    $inputs[$file] = Fingerprint $file
    $file
}
function Window([int]$N, [int]$Us, [int]$Draws, [int]$Shown, [switch]$Summary) {
    # Native producer order, with an intentionally unrepresentative short headline.
    $t = '2026-12-14T10:00:05.000000Z  INFO larp_gpu::host:'
    $ms = ($Us / 1000.0).ToString('F1', [CultureInfo]::InvariantCulture)
    if (!$Summary) {
        "$t frame sample shown=$Shown pso_wait_us=None gpu_busy=0.0 cpu=None system_cpu=None thread=None resident_mb=0 free_mb=None commit_mb=None vram_mb=None budget_mb=None intervals_us=[$((@($Us)*$N) -join ', ')]"
    }
    "$t times between presents over $N frames: shortest $ms ms, median $ms, 95th percentile $ms, 99th $ms, longest $ms; change from one to the next: median 0.0 ms, 95th percentile 0.0, largest 0.0; total interval $([long]$N*$Us) us"
    "$t 16.7 fps, 60.0 ms/frame (1.0 ms preparing: copies 0.0 ms 0.0 MB; 12.0 ms on the GPU; 0.1 ms copying back 0.0 MB), $Draws draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions"
}
function Reject-Gap([string]$Id,[string[]]$Broken) {
    # Surplus complete pairs beyond the target must not cover a damaged pair.
    $path = Fixture $Id ($w1 + $Broken + $w2 + $w3 + $w4)
    foreach ($first in 1,3) {
        Reject { & $Bench -AnalyzeLog $path -Run 1 -FirstWindow $first -WindowCount 2 -ReportDir $reports -Tag a } $brokenReason "$Id/$first"
    }
}
$brokenReason = 'exact|orphan|malformed|missing|duplicate|out-of-order|mismatch|invalid|incomplete|unexpected'
$start = "[launcher] Play $([char]0x2022) synthetic.exe"
$end = '[launcher] Play finished'
$w1 = @(Window 99 10000 0 99)     # 0.99 s: an integer -Seconds cannot select it alone
$w2 = @(Window 100 50000 3000 100)
$w3 = @(Window 50 100000 2400 50)
$w4 = @(Window 125 40000 4300 125)
$s1 = @(Window 20 50000 2600 20 -Summary)
$s2 = @(Window 10 100000 0 10 -Summary)
$meta = @('max_render=1120x624 max_upscale=1920x1080', 'frame generation off at the start')
[void](New-Item -ItemType Directory -Path $root)
try {
    [void][IO.Directory]::CreateDirectory($reports)
    $log = Fixture 'direct' ($meta + $w1 + $w2 + $w3 + $w4)
    $stdout = Fixture 'direct-out' @('frame generation off at the start')
    $legacy = & $Bench -AnalyzeLog $log -MinDraws 0 -Warmup 0 -Seconds 1
    Check $legacy.frames 199 'old elapsed selector unchanged'
    Check $legacy.windows 2 'elapsed overshoots a sub-second window'
    $one = & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 1 -WindowCount 1
    Check $one.frames 99 'first observed complete pair'
    Check $one.seconds 0.99 'sub-second select'
    Check $one.drawsMin 0 'no minimum draw gate'
    Check $one.onePercentLow $null 'fewer than 100 intervals'
    $plain = Fixture 'plain' @($w1 + $w2 | ForEach-Object { $_ -replace '^.*? INFO larp_gpu::host:', 'host:' })
    Check (& $Bench -AnalyzeLog $plain -Run 1 -FirstWindow 1 -WindowCount 2).frames 199 'visible ordinals do not use UTC'
    $a = & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 2 -WindowCount 2 -Tag a -ReportDir $reports -CompanionStdout $stdout
    Check $a.selectionMode 'exact-windows' 'explicit ordinal mode'
    Check $a.firstWindow 2 'start'
    Check $a.lastWindow 3 'end inclusive'
    Check $a.windowCount 2 'requested count'
    Check $a.windows 2 'actual count'
    Check $a.discardedSeconds 0.99 'actual discarded prefix'
    Check $a.frames 150 'all selected frames'
    Check $a.seconds 10 'whole selected duration'
    Check $a.baseFps 15 'sum(N) / sum(time)'
    Check $a.p99ms 100 'pooled tail retained'
    Check $a.onePercentLow 10 'slowest ceil(N/100) intervals retained'
    Check $a.drawsMin 2400 'slow part included'
    Check $a.rawCoverage 'full' 'unrounded data complete'
    Check $a.startupGeneration 'off' 'companion remains independent'
    foreach ($k in 'warmup','minDraws','requestedSeconds') { Check $a.$k $null "$k inactive" }
    $tail = & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 4 -WindowCount 1
    Check $tail.frames 125 'last window'
    Check $tail.discardedSeconds 10.99 'discarded prefix is not rounded'
    $summaryLog = Fixture 'summary' ($s1 + $s2)
    $summary = & $Bench -AnalyzeLog $summaryLog -Run 1 -FirstWindow 1 -WindowCount 2
    Check $summary.baseFps 15 'no raw needed for exact base'
    Check $summary.frames 30 'summary N'
    Check $summary.drawsMin 0 'late low draws retained'
    Check $summary.rawCoverage 'incomplete' 'not raw'
    Check $summary.p99ms $null 'no invented tail'
    $higher = Fixture 'shown' @(Window 125 40000 4300 250)
    $generated = & $Bench -AnalyzeLog $higher -Run 1 -FirstWindow 1 -WindowCount 1
    Check $generated.baseFps 25 'base independent of shown'
    Check $generated.shownFps 50 'a different shown count is valid evidence, not the base count'
    $zero = Fixture 'zero-shown' @(Window 100 50000 100 0)
    $r = & $Bench -AnalyzeLog $zero -Run 1 -FirstWindow 1 -WindowCount 1
    Check $r.shownFps 0 'zero shown is representable'
    $ansi = [string][char]27
    $wrapped = @($meta + $w1 + $w2 + $w3 | ForEach-Object { "[stderr] ${ansi}[32m$_${ansi}[0m" })
    $launcher = Fixture 'wrapper' (@($start) + $s2 + @('[launcher] Play stopped', $start) + $wrapped + @('[launcher] Game stopped', $start) + $w4 + @($end))
    $run2 = & $Bench -AnalyzeLog $launcher -Run 2 -FirstWindow 2 -WindowCount 2
    Check $run2.run 2 'launcher run ordinal'
    Check $run2.frames 150 'ANSI wrapper, no cross-play merge'
    $run3 = & $Bench -AnalyzeLog $launcher -Run 3 -FirstWindow 1 -WindowCount 1
    Check $run3.frames 125 'new play resets ordinal'
    $short = 'not enough|incomplete|unavailable|no complete|requested|range'
    Reject { & $Bench -AnalyzeLog $launcher -Run 1 -FirstWindow 1 -WindowCount 2 } $short 'do not join adjacent Play'
    Reject { & $Bench -AnalyzeLog $launcher -Run 2 -FirstWindow 3 -WindowCount 2 } $short 'do not cross Game stopped'
    Reject { & $Bench -AnalyzeLog $log -Run 2 -FirstWindow 1 -WindowCount 1 } 'not found' 'direct is run one'
    $copy = Fixture 'copy' @($w1 | ForEach-Object { "[10:12:34] [stderr] $_" })
    Reject { & $Bench -AnalyzeLog $copy -Run 1 -FirstWindow 1 -WindowCount 1 } 'Launcher Copy' 'Copy guard still active'
    $fg = @('XeSS frame generation: its swap chain presents', 'frame generation: off')
    $xe = @($fg[0], 'XeSS frame generation: generating shown=2')
    $oldIntel = Fixture 'old-intel' ($meta + $xe + $w1)
    $newIntel = Fixture 'new-intel' ($meta + $xe + @($w1[0].Replace(' intervals_us=', ' shown_complete=true intervals_us='), $w1[1], $w1[2]))
    $oldRate = & $Bench -AnalyzeLog $oldIntel -Run 1 -FirstWindow 1 -WindowCount 1
    $newRate = & $Bench -AnalyzeLog $newIntel -Run 1 -FirstWindow 1 -WindowCount 1
    Check $oldRate.shownFps $null 'old XeSS sample has no measured output'
    Check $oldRate.baseFps $newRate.baseFps 'exact base independent of XeSS reporting'
    Check ($newRate.shownFps -gt 0) $true 'exact XeSS output available'
    $fgIn = Fixture 'fg-in' ($meta + $s1 + $fg + $s2)
    $fgOut = Fixture 'fg-out' ($meta + $fg + $s1 + $s2)
    $fgCross = Fixture 'fg-cross' ($meta + @($fg[0]) + $s1 + @($fg[1]) + $s2)
    $report = & $Bench -AnalyzeLog $fgIn -Run 1 -FirstWindow 2 -WindowCount 1
    Check $report.generationPositiveWindows 1 'positive event within selected window'
    Check $report.generation 'off' 'last state off does not cancel event'
    Check (& $Bench -AnalyzeLog $fgOut -Run 1 -FirstWindow 2 -WindowCount 1).generationPositiveWindows 0 'ignored event before boundary'
    Check (& $Bench -AnalyzeLog $fgCross -Run 1 -FirstWindow 2 -WindowCount 1).generationPositiveWindows 1 'state persisted across skipped boundary'
    $brokenPlay = Fixture 'bad-launch' (@('[launcher] Play synthetic.exe') + $w2 + @($end))
    Reject { & $Bench -AnalyzeLog $brokenPlay -Run 1 -FirstWindow 1 -WindowCount 1 } 'launcher' 'no invented Play header'
    $inv = 'FirstWindow|WindowCount|exact|Run|Warmup|Seconds|MinDraws|range'
    Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 2 } $inv 'missing count'
    Reject { & $Bench -AnalyzeLog $log -Run 1 -WindowCount 2 } $inv 'missing start'
    Reject { & $Bench -AnalyzeLog $log -FirstWindow 2 -WindowCount 2 } $inv 'missing explicit run'
    Reject { & $Bench -AnalyzeLog $log -Run 0 -FirstWindow 2 -WindowCount 2 } $inv 'automatic latest forbidden'
    # PS's Int32 binder silently converts 1.6 to 2 and '1,2' to 12.
    foreach ($bad in 1.6, '1,2', '1e0', '0x1', 0,-1) {
        Reject { & $Bench -AnalyzeLog $launcher -Run $bad -FirstWindow 1 -WindowCount 1 } $inv 'non-integral or non-positive run'
        Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow $bad -WindowCount 1 } $inv 'invalid start'
        Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 1 -WindowCount $bad } $inv 'invalid count'
    }
    Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 2147483647 -WindowCount 2 } $inv 'end overflow'
    foreach ($k in 'Warmup','Seconds','MinDraws') {
        foreach ($v in 0,1) {
            $forbidden = @{}; $forbidden[$k] = $v
            Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 1 -WindowCount 1 @forbidden } $inv "explicit $k=$v"
        }
    }
    $incomplete = Fixture 'tail' ($w1 + $w2[0..1])
    $ok = & $Bench -AnalyzeLog $incomplete -Run 1 -FirstWindow 1 -WindowCount 1
    Check $ok.frames 99 'ignore tail strictly after selected end'
    Reject { & $Bench -AnalyzeLog $incomplete -Run 1 -FirstWindow 1 -WindowCount 2 } $short 'missing final headline'
    Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 5 -WindowCount 1 } $short 'range outside observed data'
    Reject { & $Bench -AnalyzeLog $log -Run 1 -FirstWindow 1 -WindowCount 9 } $short '4/9 not enough'
    $seven = Fixture 'seven' ($s1*7)
    Reject { & $Bench -AnalyzeLog $seven -Run 1 -FirstWindow 1 -WindowCount 9 } $short '7/9 not enough'
    $empty = Fixture 'empty' $meta
    Reject { & $Bench -AnalyzeLog $empty -Run 1 -FirstWindow 1 -WindowCount 9 } $short '0/9 not enough'
    $rawLate = Fixture 'raw-late' ($s1 + $w2 + $w3)
    Reject { & $Bench -AnalyzeLog $rawLate -Run 1 -FirstWindow 2 -WindowCount 1 } $brokenReason 'missing early raw sample'
    $post = Fixture 'post' ($w1 + $w2 + @('host: malformed fps, x ms/frame, x draws/frame'))
    Check (& $Bench -AnalyzeLog $post -Run 1 -FirstWindow 1 -WindowCount 2).frames 199 'do not inspect after selected end'
    $spoof = Fixture 'wrong-stream' (@($s1[0], ('[stdout] ' + $s1[1])) + $s2)
    Reject { & $Bench -AnalyzeLog $spoof -Run 1 -FirstWindow 1 -WindowCount 1 } $brokenReason 'do not accept an unrelated stdout headline'
    $badEarly = Fixture 'bad-start' (@($w2[2]) + $w1 + $w2)
    Reject { & $Bench -AnalyzeLog $badEarly -Run 1 -FirstWindow 1 -WindowCount 1 } $brokenReason 'do not rebase after orphan'
    # No raw in either pair: prove the explicit total checks, not just mixed-mode rejection.
    $summaryBad = @(
        $s1[0].Replace('shortest 50.0 ms','unknown')
        $s1[0].Replace('shortest 50.0 ms','shortest 5..0 ms')
        $s1[0].Replace('20 frames','1 frames')
        $s1[0].Replace('1000000 us','0 us')
        $s1[0].Replace('1000000 us','1 us')
        $s1[0].Replace('1000000 us','85899345901 us')
        $s1[0].Replace('1000000 us','1000000 us junk')
        $s1[0].Replace('1000000 us','1000000 us; total interval 1000000 us')
        $s1[0].Replace('1000000 us','18446744073709551616 us')
        $s1[0].Replace('20 frames','18446744073709551616 frames')
    )
    for ($i=0; $i -lt $summaryBad.Length; $i++) {
        $test = Fixture "summary-bad-$i" (@($summaryBad[$i], $s1[1]) + $s1 + $s2)
        Reject { & $Bench -AnalyzeLog $test -Run 1 -FirstWindow 2 -WindowCount 1 } $brokenReason "summary-bad-$i"
    }
    Reject-Gap 'raw-missing' @($w2[1],$w2[2])
    Reject-Gap 'orphan-host' @($w2[2])
    Reject-Gap 'orphan-timing' @($w2[1])
    Reject-Gap 'orphan-invalid-timing' @($w2[1].Replace('total interval','duration'))
    Reject-Gap 'orphan-invalid-raw' @($w2[0].Replace('frame sample','broken sample'))
    Reject-Gap 'duplicate-timing' @($w2[1],$w2[1],$w2[2])
    Reject-Gap 'duplicate-raw' (@($w2[0]) + $w2)
    Reject-Gap 'missing-timing' @($w2[0],$w2[2])
    Reject-Gap 'raw-after-timing' @($w2[1],$w2[0],$w2[2])
    Reject-Gap 'wrong-n' @($w2[0],$w2[1].Replace('100 frames','101 frames'),$w2[2])
    Reject-Gap 'wrong-sum' @($w2[0],$w2[1].Replace('5000000 us','5000001 us'),$w2[2])
    Reject-Gap 'broken-n' @($w2[1].Replace('100 frames','10z frames'),$w2[2])
    Reject-Gap 'one-interval' @($w2[1].Replace('100 frames','1 frames'),$w2[2])
    Reject-Gap 'duration-shorter-than-n' @($w2[1].Replace('5000000 us','1 us'),$w2[2])
    Reject-Gap 'duration-above-u32-n' @($w2[1].Replace('5000000 us','429496729501 us'),$w2[2])
    Reject-Gap 'zero-total' @($w2[1].Replace('5000000 us','0 us'),$w2[2])
    Reject-Gap 'bad-unit' @($w2[1].Replace('5000000 us','5000000 ms'),$w2[2])
    Reject-Gap 'truncated-total' @($w2[0],$w2[1].Split(';')[-3],$w2[2])
    Reject-Gap 'bad-head' @($w2[1],$w2[2].Replace('16.7 fps','16..7 fps'))
    Reject-Gap 'lost-head' @($w2[0],$w2[1])
    Reject-Gap 'bad-shown' @($w2[0].Replace('shown=100','shown=oops'),$w2[1],$w2[2])
    Reject-Gap 'missing-shown' @($w2[0].Replace('shown=100 ',''),$w2[1],$w2[2])
    Reject-Gap 'shown-too-big' @($w2[0].Replace('shown=100','shown=18446744073709551616'),$w2[1],$w2[2])
    Reject-Gap 'double-shown' @($w2[0].Replace('shown=100','shown=100 shown=101'),$w2[1],$w2[2])
    Reject-Gap 'zero-interval' @($w2[0].Replace('[50000,','[0,'),$w2[1],$w2[2])
    Reject-Gap 'no-closing-bracket' @($w2[0].TrimEnd(']'),$w2[1],$w2[2])
    Reject-Gap 'bad-array-tail' @(($w2[0] + ' intervals_us=[1, 2]'),$w2[1],$w2[2])
    Reject-Gap 'bare-sample' @(($w2[0] -replace 'frame sample .*$', 'frame sample'),$w2[1],$w2[2])
    # Same count and total can hide a completely different tail. Meter::intervals_line
    # prints ranks from the same raw input, including absolute adjacent changes.
    $uneven = @(10000,10000,90000,90000) + @(50000)*96
    $reordered = @(10000,10000) + @(50000)*96 + @(90000,90000)
    $raw = $w2[0] -creplace 'intervals_us=.*$', ('intervals_us=[' + ($uneven -join ', ') + ']')
    $swapped = $w2[0] -creplace 'intervals_us=.*$', ('intervals_us=[' + ($reordered -join ', ') + ']')
    $ranked = $w2[1].Replace('shortest 50.0','shortest 10.0').Replace('99th 50.0','99th 90.0').Replace('longest 50.0','longest 90.0').Replace('largest 0.0','largest 80.0')
    $valid = Fixture 'valid-uneven' @($raw,$ranked,$w2[2])
    $unevenReport = & $Bench -AnalyzeLog $valid -Run 1 -FirstWindow 1 -WindowCount 1
    Check $unevenReport.p99ms 90 'valid uneven rank'
    Check $unevenReport.onePercentLow 11.11 'valid uneven tail'
    Reject-Gap 'different-tail' @($raw,$w2[1],$w2[2])
    Reject-Gap 'hidden-tail' @($w2[0],$ranked,$w2[2])
    Reject-Gap 'different-steps' @($swapped,$ranked,$w2[2])
    $rankId = 0
    foreach ($mark in 'shortest 50.0','median 50.0','95th percentile 50.0','99th 50.0','longest 50.0',
                      'median 0.0','95th percentile 0.0','largest 0.0') {
        $other = $mark.Substring(0,$mark.Length-1) + '1'
        Reject-Gap "bad-rank-$rankId" @($w2[0],$w2[1].Replace($mark,$other),$w2[2])
        $rankId++
    }
    Reject-Gap 'missing-rank' @($w2[0],$w2[1].Replace(', 99th 50.0',''),$w2[2])
    $two = @(Window 2 20000 1 2)
    $two[0] = $two[0].Replace('[20000, 20000]','[30000, 10000]')
    $two[1] = $two[1].Replace('20.0','30.0').Replace('shortest 30.0','shortest 10.0').Replace('median 0.0','median 20.0').Replace('percentile 0.0','percentile 20.0').Replace('largest 0.0','largest 20.0')
    $pair = Fixture 'upper-half' $two
    Check (& $Bench -AnalyzeLog $pair -Run 1 -FirstWindow 1 -WindowCount 1).p50ms 30 'positive half index rounds up'
    foreach ($us in 49950,50050) {
        $tie = @(Window 100 $us 1 100)
        $tie[1] = $w2[1].Replace('5000000 us',"$($us*100) us")
        $tieLog = Fixture "tie-$us" $tie
        Check (& $Bench -AnalyzeLog $tieLog -Run 1 -FirstWindow 1 -WindowCount 1).p99ms ($us / 1000.0) 'allow 50us formatting tie'
    }
    foreach ($us in 49949,50051) {
        $outside = @(Window 100 $us 1 100)
        $outside[1] = $w2[1].Replace('5000000 us',"$($us*100) us")
        Reject-Gap "outside-$us" $outside
    }
    $abbrev = $w2[1] -creplace ' ms, median .*; total interval ', ' ms; total interval '
    $shortRow = Fixture 'short-summary' @($w2[0],$abbrev,$w2[2])
    Check (& $Bench -AnalyzeLog $shortRow -Run 1 -FirstWindow 1 -WindowCount 1).baseFps 20 'shortest-only form'
    Reject-Gap 'shortest-only-conflict' @($raw,$abbrev,$w2[2])
    # Optional threshold records can be sparse. They must not overrule the
    # raw samples, fill a different tail or lend unsupported split timings.
    function Hitches([long[]]$Us) {
        foreach ($u in $Us) {
            $ms = ($u / 1000.0).ToString('F1', [CultureInfo]::InvariantCulture)
            "2026-12-14T10:00:05.000000Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=$ms present_ms=1.5 dlssfg_ms=0.0 prep_ms=2.0 pre_prep_ms=0.0 gpu_wait_ms=3.0 draws=3000 making=0"
        }
    }
    function Check-Hitches([string]$Id,[string[]]$Lines,[string]$Status,[string]$Coverage,$Tail) {
        $p = Fixture "hitch-$Id" $Lines
        $v = & $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1
        Check $v.rawCoverage $Coverage "$Id tail authority"
        Check $v.onePercentLow $Tail "$Id one-percent low"
        Check $v.hitchCoverage $Status "$Id optional evidence"
        if ($Status -eq 'complete') {
            Check $v.prepMs 2 "$Id prep"
            Check $v.gpuWaitMs 3 "$Id GPU wait"
        } else {
            Check $v.prepMs $null "$Id no prep"
            Check $v.gpuWaitMs $null "$Id no GPU wait"
        }
        Check $v.baseFps 20 "$Id base remains valid"
    }
    $uniformH = @(Hitches (@(50000)*100))
    $unevenH = @(Hitches $uneven)
    $swappedH = @(Hitches $reordered)
    $noRaw = @($ranked,$w2[2])
    $withRaw = @($raw,$ranked,$w2[2])
    Check-Hitches 'hidden' ($uniformH + $noRaw) incomplete incomplete $null
    Check-Hitches 'good' ($unevenH + $noRaw) complete rounded-hitch 11.11
    Check-Hitches 'absent' $noRaw none incomplete $null
    Check-Hitches 'sparse' ($unevenH[0..98] + $noRaw) incomplete incomplete $null
    Check-Hitches 'different' ($unevenH + $w2[1..2]) incomplete incomplete $null
    Check-Hitches 'steps' ($swappedH + $noRaw) incomplete incomplete $null
    Check-Hitches 'short-only' ($uniformH + @($abbrev,$w2[2])) incomplete incomplete $null
    Check-Hitches 'with-raw' ($unevenH + $withRaw) complete full 11.11
    Check-Hitches 'raw-sparse' ($unevenH[0..98] + $withRaw) incomplete full 11.11
    Check-Hitches 'raw-hidden' ($uniformH + $withRaw) incomplete full 11.11
    Check-Hitches 'raw-steps' ($swappedH + $withRaw) incomplete full 11.11
    Check-Hitches 'post-summary' ($unevenH[0..98] + @($ranked,$unevenH[99],$w2[2])) incomplete incomplete $null
    Check-Hitches 'post-sample' ($unevenH[0..98] + @($raw,$unevenH[99],$ranked,$w2[2])) incomplete full 11.11
    $badH = @('dt_ms=500000000000000000000000000000.0','dt_ms=50.01','dt_ms=50.0 dt_ms=50.0','dt_ms=50.0 prep_ms=3.0','dt_ms=50.0 gpu_wait_ms=0.0','dt_ms=bad')
    for ($i=0; $i -lt $badH.Count; $i++) {
        $first = $uniformH[0].Replace('dt_ms=50.0',$badH[$i])
        Check-Hitches "invalid-$i" (@($first) + $uniformH[1..99] + $w2) incomplete full 20
    }
    $hugeH = $uniformH[0].Replace('prep_ms=2.0','prep_ms=99999999999999999.0')
    Check-Hitches 'impossible-prep' (@($hugeH) + $uniformH[1..99] + $w2) incomplete full 20
    Check-Hitches 'extra' (@('hitch: frame interval exceeded threshold') + $uniformH + $w2) incomplete full 20
    # A displayed duration has one rounded endpoint. A change has two.
    # Raw [50049,50051] becomes [50.0,50.1], but its 2-us change is 0.0.
    # Raw [50051,50149] becomes [50.1,50.1], but its 98-us change is 0.1.
    foreach ($case in 'plus','minus') {
        $pairH = @(Hitches @(50000,50100))
        $pairT = 'host: times between presents over 2 frames: shortest 50.0 ms, median 50.1, 95th percentile 50.1, 99th 50.1, longest 50.1; change from one to the next: median 0.0 ms, 95th percentile 0.0, largest 0.0; total interval 100100 us'
        if ($case -eq 'minus') {
            $pairH = @(Hitches @(50100,50100))
            $pairT = $pairT.Replace('50.0','50.1').Replace(' 0.0',' 0.1').Replace('100100 us','100200 us')
        }
        $p = Fixture "step-$case" ($pairH + @($pairT,$w2[2]))
        Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage complete "$case 100-us step tolerance"
        $p = Fixture "beyond-$case" ($pairH + @(($pairT -replace 'largest 0\.[01];','largest 0.3;'),$w2[2]))
        Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage incomplete "$case over step tolerance"
    }
    # Even on a 50 us tie, both lines format the same duration in the same
    # producer. Opposite displayed tenths cannot both be correct.
    $tieRaw = @(Window 100 50050 1 100)
    $tieRaw[1] = $w2[1].Replace('5000000 us','5005000 us')
    $p = Fixture 'tie-same' ($uniformH + $tieRaw)
    Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage complete '50 us same side'
    $p = Fixture 'tie-opposite' (@(Hitches (@(50100)*100)) + $tieRaw)
    $tc = & $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1
    Check $tc.hitchCoverage incomplete '50 us inconsistent published side'
    Check $tc.rawCoverage full 'untrusted optional records preserve raw data'
    Check $tc.gpuWaitMs $null 'no inconsistent GPU wait'
    $shortRaw = @($w2[0],$abbrev,$w2[2])
    Check-Hitches 'short-with-raw' ($uniformH + $shortRaw) complete full 20
    # Swapping these two lines preserves all rounded ranks, sums and counts.
    # Per-index matching is mandatory if the raw intervals are available.
    $edgeRaw = @(Window 2 50050 1 2)
    $edgeRaw[0] = $edgeRaw[0].Replace('[50050, 50050]','[50049, 50051]')
    $edgeRaw[1] = 'host: times between presents over 2 frames: shortest 50.0 ms, median 50.1, 95th percentile 50.1, 99th 50.1, longest 50.1; change from one to the next: median 0.0 ms, 95th percentile 0.0, largest 0.0; total interval 100100 us'
    $p = Fixture 'edge-matched' (@(Hitches @(50000,50100)) + $edgeRaw)
    Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage complete 'paired 49 us'
    $p = Fixture 'edge-swapped' (@(Hitches @(50100,50000)) + $edgeRaw)
    Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage incomplete 'unpaired 51 us'
    $low = @(Window 2 1000 1 2 -Summary)
    $p = Fixture 'below-threshold' (@(Hitches @(1000,1000)) + @($low[0].Replace('2000 us','1999 us'),$low[1]))
    Check (& $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1).hitchCoverage incomplete 'below minimum logged duration'
    $wrappedH = @($uniformH | ForEach-Object { "[stderr] $([char]27)[33m$_$([char]27)[0m" })
    Check-Hitches 'native-stderr' ($wrappedH + $w2) complete full 20
    Check-Hitches 'wrong-stream' (@("[stdout] $($uniformH[0])") + $uniformH[1..99] + $w2) incomplete full 20
    $legacyH = Fixture 'legacy-unchanged' ($uniformH + $noRaw)
    $legacyReport = & $Bench -AnalyzeLog $legacyH -MinDraws 0 -Seconds 0 -Warmup 0
    Check $legacyReport.rawCoverage rounded-hitch 'elapsed mode unchanged'
    Check $legacyReport.PSObject.Properties['hitchCoverage'] $null 'no new elapsed field'
    $prefix = Fixture 'skip-hitches' ($swappedH + $noRaw + $unevenH + $noRaw)
    $validLater = & $Bench -AnalyzeLog $prefix -Run 1 -FirstWindow 2 -WindowCount 1
    Check $validLater.hitchCoverage complete 'unselected hitches are not evidence'
    $partial = & $Bench -AnalyzeLog $prefix -Run 1 -FirstWindow 1 -WindowCount 2
    Check $partial.hitchCoverage incomplete 'a later match cannot cover a conflict'
    Check $partial.prepMs $null 'no partial split timing'
    Check $partial.rawCoverage incomplete 'no partial tails'
    Check $partial.baseFps 20 'both windows contribute to base'
    Check @(Get-ChildItem -LiteralPath $reports -File).Count 1 'failed exact analyses never publish'
    $b = & $Bench -AnalyzeLog $log -Tag b -MinDraws 0 -Warmup 0 -Seconds 1 -ReportDir $reports
    $c = & $Bench -AnalyzeLog $log -Tag c -Run 1 -FirstWindow 3 -WindowCount 2 -ReportDir $reports
    $d = & $Bench -AnalyzeLog $log -Tag d -Run 1 -FirstWindow 2 -WindowCount 2 -ReportDir $reports
    Check $b.selectionMode 'elapsed' 'elapsed metadata'
    foreach ($k in 'firstWindow','windowCount','lastWindow') { Check $b.$k $null "$k inactive" }
    # A v1 report without selection fields is elapsed, not an implicit exact report.
    $old = $b | Select-Object -Property * -ExcludeProperty selectionMode,firstWindow,lastWindow,windowCount,upscalerContext,firstDispatchRequest,effectiveUpscaler
    function Save-SyntheticReport($Item, $Id) {
        $Item.tag = $Id
        $file = Join-Path $reports ('bench-202612141010101234567-' + [guid]::NewGuid().ToString('N') + "-$Id.json")
        $stream = [IO.File]::Open($file, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
        try {
            $bytes = [Text.Encoding]::UTF8.GetBytes(($Item | ConvertTo-Json))
            $stream.Write($bytes, 0, $bytes.Length)
        } finally { $stream.Dispose() }
    }
    Save-SyntheticReport $old 'o'
    Save-SyntheticReport ($a | Select-Object -Property * -ExcludeProperty selectionMode) 'x'
    $changed = $a | Select-Object -Property *
    $changed.lastWindow = 5
    Save-SyntheticReport $changed 'y'
    $changed.lastWindow = 3
    $changed.selectionMode = 'other'
    Save-SyntheticReport $changed 'z'
    foreach ($bad in 'x','y','z') {
        Reject { & $Bench -Compare @('a',$bad) -ReportDir $reports 3>$null } 'selection|range' "bad report $bad"
    }
    $legacyMixed = & $Bench -Compare o,a -ReportDir $reports 3>$null
    Check (($legacyMixed.warnings -join ' ') -match 'selection mode') $true 'older report + exact'
    $legacySame = & $Bench -Compare o,b -ReportDir $reports 3>$null
    Check (($legacySame.warnings -join ' ') -match 'selection mode') $false 'older report + elapsed'
    $mixed = & $Bench -Compare a,b -ReportDir $reports 3>$null
    Check (($mixed.warnings -join ' ') -match 'selection mode') $true 'explicit mixed-mode warning'
    Check $mixed.baseline.selectionMode 'exact-windows' 'exact mode JSON persisted'
    Check $mixed.baseline.lastWindow 3 'exact right bound persisted'
    $other = & $Bench -Compare a,c -ReportDir $reports 3>$null
    Check (($other.warnings -join ' ') -match 'exact window range') $true 'ordinal mismatch warning'
    $same = & $Bench -Compare a,d -ReportDir $reports 3>$null
    Check (($same.warnings -join ' ') -match 'selection mode|exact window range') $false 'no spurious selection warnings'
    Check $same.delta.baseFps 0 'identical replay'
    Check @(Get-ChildItem -LiteralPath $reports -File).Count 8 'compare never writes'
    # A context label is not a successful dispatch. Render and output
    # retain the old context maximum fields even for a smaller request.
    $ct = '2026-12-14T10:00:00.000000Z  INFO larp_gpu::dlss: upscaler: the title made its FidelityFX context'
    $flags = 'flags=0x1 hdr=true depth_inverted=false auto_exposure=false max_render=1120x624 max_upscale=1920x1080'
    $fsr = "$ct upscaler=FSR $flags"
    $xe = "$ct upscaler=`"XeSS`" $flags"
    $dlss = "$ct upscaler=DLSS $flags"
    $req = "2026-12-14T10:00:00.100000Z DEBUG larp_gpu::dlss: upscaler: the title's first upscaler dispatch render=1120x624 upscale=1920x1080 jitter=0 0 motion_scale=1120 624 frame_ms=50 pre_exposure=1 reset=false exposure_given=false upscaler=FSR"
    $small = $req.Replace('1120x624','960x544')
    function Context-Row([string]$Id,[string[]]$Events) {
        $p = Fixture "context-$Id" ($meta + $Events + $w2)
        & $Bench -AnalyzeLog $p -Run 1 -FirstWindow 1 -WindowCount 1
    }
    $f = Context-Row 'fsr' @($fsr,$req)
    $xeRow = Context-Row 'xe' @($xe,$req.Replace('upscaler=FSR','upscaler=XeSS'))
    $sm = Context-Row 'small' @($fsr,$small)
    $flip = Context-Row 'flip' @($fsr,$xe,$fsr,$req)
    $sameRow = Context-Row 'same' @("[stderr] $([char]27)[32m$fsr$([char]27)[0m",$fsr,$req)
    Save-SyntheticReport $f 'e'
    Save-SyntheticReport $xeRow 'f'
    Save-SyntheticReport $sm 'g'
    Save-SyntheticReport $flip 'h'
    Save-SyntheticReport $sameRow 'i'
    foreach ($pair in 'e,f','e,h','o,e') {
        $comparison = & $Bench -Compare $pair -ReportDir $reports 3>$null
        Check (($comparison.warnings -join ' ') -match 'upscaler context') $true "$pair advisory"
    }
    $sizes = & $Bench -Compare e,g -ReportDir $reports 3>$null
    Check (($sizes.warnings -join ' ') -match 'dispatch request') $true 'different requested size'
    Check $sizes.delta.baseFps 0 'warning leaves timings intact'
    $equal = & $Bench -Compare e,i -ReportDir $reports 3>$null
    Check $equal.warnings.Count 0 'identical native context and request'
    Check $f.upscalerContext FSR 'native context'
    Check $xeRow.upscalerContext XeSS 'quoted backend'
    Check $flip.upscalerContext mixed 'switch within one window survives the final label'
    Check $sm.render '1120x624' 'unchanged render limit'
    Check $sm.output '1920x1080' 'unchanged output limit'
    Check $sm.firstDispatchRequest 'FSR 960x544->1920x1080' 'separate request'
    Check $sm.effectiveUpscaler unknown 'even a request does not prove execution'
    $only = Context-Row 'only' @($dlss)
    Check $only.upscalerContext DLSS 'DLSS context'
    Check $only.firstDispatchRequest unknown 'missing debug evidence'
    Check $only.effectiveUpscaler unknown 'context only'
    $debugOnly = Context-Row 'debug' @($req)
    Check $debugOnly.upscalerContext unknown 'no context inferred from a request'
    Check $debugOnly.firstDispatchRequest 'FSR 1120x624->1920x1080' 'request without context'
    $badContext = @("[stdout] $fsr","note: $xe",$fsr.Replace('gpu::dlss','gpu::fsr'),
                    "$fsr upscaler=XeSS",$dlss.Replace('DLSS','FSR2'),$xe.Replace('XeSS','xess'),
                    "upscaler=FSR $flags","XeSS frame generation: generating shown=2")
    for ($i=0; $i -lt $badContext.Count; $i++) {
        $badRow = Context-Row "foreign-$i" @($badContext[$i])
        Check $badRow.upscalerContext unknown "no false context $i"
        Check $badRow.baseFps 20 "no timing change $i"
    }
    $repeat = Context-Row 'duplicate' @($fsr,$req,$small)
    Check $repeat.firstDispatchRequest mixed 'duplicate first request is ambiguous'
    $discarded = Fixture 'context-ordinal' (@($fsr,$xe,$fsr) + $w2 + $w3)
    Check (& $Bench -AnalyzeLog $discarded -Run 1 -FirstWindow 2 -WindowCount 1).upscalerContext FSR 'ignore a warmup-only switch'
    Check (& $Bench -AnalyzeLog $discarded -Warmup 1 -Seconds 0).upscalerContext FSR 'elapsed warmup too'
    $cross = Fixture 'context-cross' (@($fsr) + $w2 + @($xe) + $w3 + $w4)
    Check (& $Bench -AnalyzeLog $cross -Run 1 -FirstWindow 2 -WindowCount 1).upscalerContext mixed 'change from inherited context'
    Check (& $Bench -AnalyzeLog $cross -Run 1 -FirstWindow 3 -WindowCount 1).upscalerContext XeSS 'new stable window'
    $twice = Fixture 'context-play' (@($start,$fsr,$req) + $w2 + @($end,$start,$xe) + $w3 + @($end))
    $second = & $Bench -AnalyzeLog $twice -Run 2 -FirstWindow 1 -WindowCount 1
    Check $second.upscalerContext XeSS 'Play isolated'
    Check $second.firstDispatchRequest unknown 'no earlier first request leaks'
    $destroy = '2026-12-14T10:00:00.500000Z DEBUG larp_gpu::dlss: upscaler: the title destroyed its FidelityFX context'
    $gone = Fixture 'context-gone' (@($fsr) + $w2 + @($destroy) + $w3 + $w4)
    Check (& $Bench -AnalyzeLog $gone -Run 1 -FirstWindow 2 -WindowCount 1).upscalerContext mixed 'context destroyed inside window'
    Check (& $Bench -AnalyzeLog $gone -Run 1 -FirstWindow 3 -WindowCount 1).upscalerContext unknown 'no stale backend after destruction'
    $quotedReq = $req.Replace('upscaler=FSR','upscaler="FSR"').Replace('jitter=0 0','jitter=-0.5 0.33333334')
    $wrappedReq = Context-Row 'wrapped-request' @("[stderr] $([char]27)[34m$quotedReq$([char]27)[0m")
    Check $wrappedReq.firstDispatchRequest 'FSR 1120x624->1920x1080' 'explicitly wrapped request'
    $badReq = @("[stdout] $req","note: $req",$req.Replace('DEBUG','INFO'),"$req upscaler=FSR",
                $req.Replace('1120x624','4294967296x624'),$req.Replace('jitter=0','jitter=bad'))
    for ($i=0; $i -lt $badReq.Count; $i++) {
        $ambiguous = Context-Row "wrong-request-$i" @($fsr,$badReq[$i])
        Check $ambiguous.firstDispatchRequest unknown "no false request $i"
        Check $ambiguous.upscalerContext FSR "invalid request does not override context $i"
    }
    $unbounded = Context-Row 'huge' @($fsr.Replace('1120x624','4294967296x624'))
    Check $unbounded.upscalerContext unknown 'native context sizes are u32'
    $late = Fixture 'context-late' (@($fsr) + $w2 + @($xe,$req) + $w3)
    $early = & $Bench -AnalyzeLog $late -Run 1 -FirstWindow 1 -WindowCount 1
    Check $early.firstDispatchRequest unknown 'request not borrowed from the future'
    Check $early.upscalerContext FSR 'context not borrowed from the future'
    Check @(Get-ChildItem -LiteralPath $reports -File).Count 13 'context comparisons do not write'
    foreach ($file in $inputs.Keys) { Check (Fingerprint $file) $inputs[$file] 'synthetic input unchanged' }
} finally {
    # Delete only generated leaves in this unique fixture directory, no recursion.
    foreach ($dir in $reports, $root) {
        if ((Test-Path -LiteralPath $dir) -and (Resolve-Path -LiteralPath $dir).ProviderPath -eq $dir -and
            $dir.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
            foreach ($file in Get-ChildItem -LiteralPath $dir -File) {
                if (($dir -eq $reports -and $file.Name -cmatch '^bench-[0-9]{21}-[0-9a-f]{32}-[abcdefghioxyz]\.json$') -or
                    ($dir -eq $root -and $inputs.ContainsKey($file.FullName))) {
                    [IO.File]::Delete($file.FullName)
                }
            }
            [IO.Directory]::Delete($dir)
        }
    }
}
"Offline ordinal benchmark: $checks checks passed."
