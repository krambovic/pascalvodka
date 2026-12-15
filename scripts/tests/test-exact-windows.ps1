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
        Reject { & $Bench -AnalyzeLog $path -Run 1 -FirstWindow $first -WindowCount 2 -ReportDir $reports } $brokenReason "$Id/$first"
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
    Check @(Get-ChildItem -LiteralPath $reports -File).Count 1 'failed exact analyses never publish'
    $b = & $Bench -AnalyzeLog $log -Tag b -MinDraws 0 -Warmup 0 -Seconds 1 -ReportDir $reports
    $c = & $Bench -AnalyzeLog $log -Tag c -Run 1 -FirstWindow 3 -WindowCount 2 -ReportDir $reports
    $d = & $Bench -AnalyzeLog $log -Tag d -Run 1 -FirstWindow 2 -WindowCount 2 -ReportDir $reports
    Check $b.selectionMode 'elapsed' 'elapsed metadata'
    foreach ($k in 'firstWindow','windowCount','lastWindow') { Check $b.$k $null "$k inactive" }
    # A v1 report without selection fields is elapsed, not an implicit exact report.
    $old = $b | Select-Object -Property * -ExcludeProperty selectionMode,firstWindow,lastWindow,windowCount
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
    foreach ($file in $inputs.Keys) { Check (Fingerprint $file) $inputs[$file] 'synthetic input unchanged' }
} finally {
    # Delete only generated leaves in this unique fixture directory, no recursion.
    foreach ($dir in $reports, $root) {
        if ((Test-Path -LiteralPath $dir) -and (Resolve-Path -LiteralPath $dir).ProviderPath -eq $dir -and
            $dir.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
            foreach ($file in Get-ChildItem -LiteralPath $dir -File) {
                if (($dir -eq $reports -and $file.Name -cmatch '^bench-[0-9]{21}-[0-9a-f]{32}-[abcdoxyz]\.json$') -or
                    ($dir -eq $root -and $inputs.ContainsKey($file.FullName))) {
                    [IO.File]::Delete($file.FullName)
                }
            }
            [IO.Directory]::Delete($dir)
        }
    }
}
"Offline ordinal benchmark: $checks checks passed."
