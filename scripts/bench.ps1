<#
.SYNOPSIS
Measure a manually recorded PascalVODKA log or compare two tagged reports.
.DESCRIPTION
Offline adaptation of PascalVODKA's scripts/bench.ps1 by PascalVODKA:
https://github.com/CheatoOfficial/pascalvodka/commit/75b0f2e417ea0f0820ca7ca9b30b4c6bc0279ba4
GPL-3.0-or-later; see LICENSE. Modified 2026-12-14 for the GTX 1070 fork.

Record the same route manually, with the same warm cache, render settings
and frame generation off. No launcher, input, settings or environment changes.
AnalyzeLog reads one completed log (latest Play by default; -Run is one-based).
Only a native Play header starts a run; stopped/ended notices are not starts.
A launcher log without a valid Play header is not a direct capture.
Use the original file, not the timestamped, filtered launcher Copy text.
MinDraws gates only the start. Discard whole windows through Warmup, then take
whole windows through Seconds (0: the remainder). Report actual elapsed time.
A truncated tail without its host line is not a window.

Alternative: -Run N -FirstWindow I -WindowCount K takes K consecutive observed
timing + host pairs, numbered from one within N. No MinDraws/Warmup/Seconds.
The skipped prefix is checked too. If frame samples are present they must
cover every pair through the selected end. Raw ranks and adjacent changes
must agree with the reported tenths of a millisecond (50 us tie tolerance).
Exact hitchCoverage is none, incomplete, or complete. Optional threshold
records only supply split timings when all intervals match. Without raw
samples they also need all eight published ranks; conflicting or partial
records leave rounded tails unavailable, not the base frame count.
An orphan or missing requested window fails. Silently missing whole pairs
cannot be detected.
Ordinals do not establish scene, cache, clock or route alignment.

Base FPS = total title frames / total seconds, not the inverse median. The
ordinary host log suffices. Pooled percentiles require complete intervals_us
(profiling adds overhead) or matching rounded hitch records for every frame.
LARP_HITCH_MS=0 disables hitch logging; a separate diagnostic run at 1 ms
can still have gaps. Do not mix it with clean timing in a performance claim.
Draw and GPU summaries are last-second snapshots, not full-window workloads.

Render/output retain the reported context limits, not per-frame sizes.
upscalerContext is the observed context backend, not frame generation.
firstDispatchRequest is optional DEBUG evidence from the chosen run up to
the selected end; it may predate the measurement. Neither context creation
nor a request proves a successful dispatch. effectiveUpscaler stays unknown.

A final off snapshot can hide an earlier generation event in a sampled window.
Zero observed positive windows is not independent proof of frame generation off.

An optional explicit -CompanionStdout <capture>-out.log paired with the direct
<capture>.log can corroborate an off-at-start message only. It never sets the
active generation mode or supplies frame data. No implicit sibling discovery.

No output file unless -ReportDir names an existing local directory for JSON.
Compare reads the latest report for each of two tags there. Review warnings,
especially different scenes or generation modes, before interpreting a delta.
.EXAMPLE
.\bench.ps1 -AnalyzeLog .\logs\launcher.log -Run 1 -Tag a -ReportDir .\bench
.EXAMPLE
.\bench.ps1 -AnalyzeLog .\logs\launcher.log -Tag b -ReportDir .\bench
.EXAMPLE
.\bench.ps1 -AnalyzeLog .\logs\launcher.log -Run 2 -FirstWindow 13 -WindowCount 9
.EXAMPLE
.\bench.ps1 -Compare a,b -ReportDir .\bench
.EXAMPLE
.\bench.ps1 -AnalyzeLog .\larp-manual.log -Warmup 0 -Seconds 0 -MinDraws 0
#>
[CmdletBinding(DefaultParameterSetName='Analyze')]
param(
    [Parameter(ParameterSetName='Analyze')][string]$AnalyzeLog,
    [Parameter(ParameterSetName='Analyze')][string]$CompanionStdout,
    [Parameter(ParameterSetName='Analyze')]$Run = 0,
    [Parameter(ParameterSetName='Analyze')][ValidateRange(0,2147483647)][int]$MinDraws = 500,
    [Parameter(ParameterSetName='Analyze')][ValidateRange(0,86400)][int]$Warmup = 20,
    [Parameter(ParameterSetName='Analyze')][ValidateRange(0,86400)][int]$Seconds = 45,
    [Parameter(ParameterSetName='Analyze')][string]$Tag = 'run',
    [Parameter(ParameterSetName='Compare')][string[]]$Compare,
    [string]$ReportDir,
    [Parameter(ParameterSetName='Analyze')]$FirstWindow,
    [Parameter(ParameterSetName='Analyze')]$WindowCount
)
Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'
$schema = 'pascal1070-bench-v1'

$exact = $PSBoundParameters.ContainsKey('FirstWindow') -or $PSBoundParameters.ContainsKey('WindowCount')
if ($exact) {
    # Validate before casting: PowerShell rounds [int]1.6 to 2 and accepts [int]'1,2' as 12.
    foreach ($key in 'Run', 'FirstWindow', 'WindowCount') {
        $id = $PSBoundParameters[$key]
        if ($id -is [array] -or [string]$id -cnotmatch '\A[1-9][0-9]{0,9}\z' -or [long]$id -gt [int]::MaxValue) {
            throw 'Use -Run N -FirstWindow I -WindowCount K together, all positive decimal integers.'
        }
    }
    $FirstWindow = [int]$FirstWindow
    $WindowCount = [int]$WindowCount
    foreach ($key in 'MinDraws', 'Warmup', 'Seconds') {
        if ($PSBoundParameters.ContainsKey($key)) { throw "Do not combine -$key with exact windows." }
    }
    $lastWindow = [long]$FirstWindow + $WindowCount - 1
    if ($lastWindow -gt [int]::MaxValue) { throw 'Exact window range is too large.' }
}
$Run = [int]$Run
if ($Run -lt 0) { throw 'Run must be non-negative.' }

function Assert-Tag([string]$Name) {
    if ($Name -cnotmatch '\A[A-Za-z0-9][A-Za-z0-9_-]{0,47}\z') {
        throw 'Use an alphanumeric tag, optionally with internal hyphens or underscores (max 48).'
    }
}

function Get-LocalPath([string]$Name, [bool]$Directory) {
    if (!$Name -or $Name -match '^[\\/]{2}|:(?![\\/])') { throw 'Expected a local filesystem path.' }
    $item = Get-Item -LiteralPath $Name -Force
    if ($item.PSProvider.Name -ne 'FileSystem' -or $item.PSIsContainer -ne $Directory -or
        $item.FullName -match '^[\\/]{2}') { throw 'Expected a local file or directory.' }
    $node = $item
    while ($null -ne $node) {
        if ($node.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Links are not supported.' }
        $node = if ($node -is [IO.DirectoryInfo]) { $node.Parent } else { $node.Directory }
    }
    $item.FullName
}

function Read-Selection($Row) {
    # Old v1 JSON was always elapsed. Do not silently downgrade an incomplete exact report.
    $errorText = 'Invalid selection mode or exact window range in report.'
    $isElapsed = !$Row.PSObject.Properties['selectionMode'] -or $Row.selectionMode -ceq 'elapsed'
    foreach ($key in 'firstWindow', 'lastWindow', 'windowCount') {
        $field = $Row.PSObject.Properties[$key]
        if ($isElapsed) {
            if ($field -and $null -ne $field.Value) { throw $errorText }
        } elseif (!$field -or ($field.Value -isnot [int] -and $field.Value -isnot [long]) -or
                  $field.Value -lt 1 -or $field.Value -gt [int]::MaxValue) { throw $errorText }
    }
    if ($isElapsed) { return 'elapsed' }
    if ($Row.selectionMode -cne 'exact-windows' -or $Row.windowCount -ne $Row.windows -or
        $Row.lastWindow -ne ([long]$Row.firstWindow + $Row.windowCount - 1)) { throw $errorText }
    'exact-windows'
}

function Read-Report([string]$Name) {
    Assert-Tag $Name
    $file = Get-ChildItem -LiteralPath $ReportDir -File -Filter "bench-*-$Name.json" |
        Where-Object { $_.Name -match "^bench-[0-9]{21}-[0-9a-f]{32}-$Name\.json$" } |
        Sort-Object Name -Descending | Select-Object -First 1
    if (!$file) { throw "No report for tag $Name." }
    $path = Get-LocalPath $file.FullName $false
    $row = [IO.File]::ReadAllText($path) | ConvertFrom-Json
    if ($row.schema -ne $schema -or $row.tag -ne $Name) { throw "Unexpected report for tag $Name." }
    $row
}

if ($PSBoundParameters.ContainsKey('ReportDir')) { $ReportDir = Get-LocalPath $ReportDir $true }
if ($PSCmdlet.ParameterSetName -eq 'Compare') {
    $tags = @(($Compare -join ',').Split(',') | ForEach-Object { $_.Trim() })
    if (!$ReportDir -or $tags.Count -ne 2 -or $tags[0] -eq $tags[1]) {
        throw 'Use -Compare a,b -ReportDir <existing directory> with two distinct tags.'
    }
    $a = Read-Report $tags[0]
    $b = Read-Report $tags[1]
    $warnings = @()
    $modeA = Read-Selection $a
    $modeB = Read-Selection $b
    if ($modeA -cne $modeB) {
        $warnings += 'Selection modes differ: exact observed windows vs elapsed thresholds. Verify alignment before comparing.'
    } elseif ($modeA -ceq 'exact-windows' -and ($a.firstWindow -ne $b.firstWindow -or $a.lastWindow -ne $b.lastWindow)) {
        $warnings += 'Exact window ranges differ. Check the manual route alignment.'
    }
    foreach ($key in 'draws', 'drawsMin', 'drawsMax') {
        if ([Math]::Abs($b.$key - $a.$key) -gt [Math]::Max(50.0, 0.1 * $a.$key)) {
            $warnings += 'Draws differ by more than max(50, 10% of baseline); check the scene and route.'
            break
        }
    }
    foreach ($key in 'render', 'output', 'generation') {
        if ($a.$key -ne $b.$key -or $a.$key -in 'mixed', 'unknown', 'XeSS pending') {
            $warnings += "$key differs or is not confirmed."
        }
    }
    $ca = $a.PSObject.Properties['upscalerContext']
    $cb = $b.PSObject.Properties['upscalerContext']
    if (!$ca -or !$cb -or $ca.Value -isnot [string] -or $cb.Value -isnot [string] -or
        $ca.Value -cnotin 'FSR', 'XeSS', 'DLSS' -or $ca.Value -cne $cb.Value) {
        $warnings += 'Upscaler context differs, changed or is unknown. Render/output are context limits only.'
    }
    $ra = $a.PSObject.Properties['firstDispatchRequest']
    $rb = $b.PSObject.Properties['firstDispatchRequest']
    if ($ra -and $rb -and ($ra.Value -cne $rb.Value -or $ra.Value -ceq 'mixed')) {
        $warnings += 'First dispatch requests differ or are ambiguous. A request may predate measurement and does not prove execution.'
    }
    $oldEvidence = $a.PSObject.Properties['generationPositiveWindows']
    $newEvidence = $b.PSObject.Properties['generationPositiveWindows']
    if (!$oldEvidence -or !$newEvidence) {
        $warnings += 'An older report lacks generation history within measurement windows.'
    } elseif (($a.generation -eq 'off' -and $oldEvidence.Value -gt 0) -or
              ($b.generation -eq 'off' -and $newEvidence.Value -gt 0)) {
        $warnings += 'Generation was reported or pending within a measurement window labelled off.'
    }
    if ($a.windows -ne $b.windows -or $a.warmup -ne $b.warmup -or
        $a.minDraws -ne $b.minDraws -or $a.requestedSeconds -ne $b.requestedSeconds -or
        [Math]::Abs($a.seconds - $b.seconds) -gt 0.1 * $a.seconds) {
        $warnings += 'Windows or measurement bounds differ.'
    }
    if ($a.rawCoverage -ne $b.rawCoverage -or $a.rawCoverage -eq 'incomplete') {
        $warnings += 'Interval coverage differs or is incomplete; do not compare latency tails.'
    }
    $delta = [ordered]@{}
    foreach ($key in 'baseFps', 'p50ms', 'p95ms', 'p99ms', 'onePercentLow', 'maxMs',
                     'draws', 'prepMs', 'gpuWaitMs', 'gpuMs') {
        $delta[$key] = if ($null -ne $a.$key -and $null -ne $b.$key) {
            [Math]::Round([double]$b.$key - [double]$a.$key, 3)
        }
    }
    foreach ($warning in $warnings) { Write-Warning $warning }
    [pscustomobject]@{ baseline = $a; candidate = $b; delta = [pscustomobject]$delta; warnings = $warnings }
    return
}

if (!$AnalyzeLog) { throw 'Use -AnalyzeLog <log file> or -Compare a,b -ReportDir <directory>.' }
Assert-Tag $Tag
$path = Get-LocalPath $AnalyzeLog $false
if ([IO.Path]::GetExtension($path) -ine '.log') { throw 'AnalyzeLog expects a .log file.' }

function Test-ContextSizes([string]$InputSize, [string]$OutputSize) {
    foreach ($n in (($InputSize + 'x' + $OutputSize) -split 'x')) {
        if ([long]$n -gt [uint32]::MaxValue) { return $false }
    }
    return $true
}

function Get-Percentile([long[]]$Sorted, [double]$Fraction) {
    # Meter::intervals_line rounds positive half indices up.
    $Sorted[[int][Math]::Floor(($Sorted.Length - 1) * $Fraction + 0.5)] / 1000.0
}

function Test-SampleRanks([string]$Timing, [long[]]$Samples, [switch]$Rounded, [switch]$Paired) {
    # Meter::intervals_line reports ranks from these same intervals and from
    # their absolute adjacent changes. Keep the existing shortest-only form.
    $ms = '([0-9]{1,7}\.[0-9])'
    $shape = $record + 'times between presents over [0-9]+ frames: shortest ' + $ms +
        ' ms(?:, median ' + $ms + ', 95th percentile ' + $ms + ', 99th ' + $ms + ', longest ' + $ms +
        '; change from one to the next: median ' + $ms + ' ms, 95th percentile ' + $ms +
        ', largest ' + $ms + ')?; total interval [0-9]+ us\z'
    if ($Timing -cnotmatch $shape) { return $false }
    $reported = $Matches
    if ($Rounded -and !$Paired -and !$reported.ContainsKey(2)) { return $false }
    $sorted = $Samples.Clone()
    [Array]::Sort($sorted)
    $expected = @($sorted[0])
    if ($reported.ContainsKey(2)) {
        $steps = [long[]]::new($Samples.Length - 1)
        for ($i = 1; $i -lt $Samples.Length; $i++) {
            $steps[$i - 1] = [Math]::Abs($Samples[$i] - $Samples[$i - 1])
        }
        [Array]::Sort($steps)
        foreach ($q in 0.50, 0.95, 0.99) { $expected += [long](1000 * (Get-Percentile $sorted $q)) }
        $expected += $sorted[-1]
        foreach ($q in 0.50, 0.95) { $expected += [long](1000 * (Get-Percentile $steps $q)) }
        $expected += $steps[-1]
    }
    # The log rounds to tenths of a millisecond. Allow both sides of a
    # half-tenth tie instead of rounding the raw microseconds a second time.
    for ($i = 0; $i -lt $expected.Count; $i++) {
        $loggedUs = [long]($reported[$i + 1].Replace('.', '')) * 100L
        $tolerance = 50
        if ($Rounded) {
            # Rounding commutes with ranking duration values. A difference
            # of two rounded endpoints can shift a change rank by one tenth.
            $tolerance = 0
            if ($i -ge 5) { $tolerance = 100 }
        }
        if ([Math]::Abs($expected[$i] - $loggedUs) -gt $tolerance) { return $false }
    }
    return $true
}

function Test-HitchTiming($Pending, [long[]]$Rounded) {
    $lower = $upper = 0L
    $hasRaw = $Pending.ContainsKey('values')
    for ($i = 0; $i -lt $Rounded.Length; $i++) {
        $dt = $Rounded[$i]
        # hitch_threshold_us is either disabled or at least one ms. dt_us
        # saturates at u32::MAX before the producer rounds it to 0.1 ms.
        $lo = [Math]::Max(1000L, $dt - 50L)
        $hi = [Math]::Min(4294967295L, $dt + 50L)
        if ($lo -gt $hi) { return $false }
        if ($hasRaw -and ($Pending['values'][$i] -lt $lo -or $Pending['values'][$i] -gt $hi)) { return $false }
        $lower += $lo
        $upper += $hi
    }
    if ($Pending.us -lt $lower -or $Pending.us -gt $upper) { return $false }
    # The producer formats both lines from the same durations. Check
    # published ranks too: on an exact tie both records must agree.
    Test-SampleRanks $Pending.hitchSummary $Rounded -Rounded -Paired:$hasRaw
}

# Locate the chosen session without reading a second log or holding its text in memory.
# Output::note writes "[launcher] <kind> <U+2022> <executable>".
# "Play stopped ..." and "Play ended ..." close a run; they never start one.
$startPlay = '\A\[launcher\] Play \u2022 \S[^\r\n]*\z'
$endPlay = '\A\[launcher\] (?:Play(?: |$)|Game stopped(?: |$)|(?:Prepare Shaders|NVIDIA Shader Profile) \u2022 \S)'
$color = '\x1b\[[0-9;]*m'
$launcherCopy = '\A\[(?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]\] \[(?:launcher|stdout|stderr)\] '
$wrapped = $false
$playCount = 0
$reader = [IO.File]::OpenText($path)
try {
    while ($null -ne ($line = $reader.ReadLine())) {
        if ($line.IndexOf([char]27) -ge 0) { $line = $line -creplace $color, '' }
        if ($line -cmatch $launcherCopy) { throw 'Launcher Copy text is not a raw log. Use the original launcher log file.' }
        if ($line.StartsWith('[launcher]', [StringComparison]::Ordinal)) {
            $wrapped = $true
            if ($line -cmatch $startPlay) { $playCount++ }
        }
    }
} finally { $reader.Dispose() }
if ($wrapped -and !$playCount) { throw 'Incomplete launcher log: no valid Play start.' }
if ($Run -eq 0) { $Run = [Math]::Max(1, $playCount) }
if ($Run -gt [Math]::Max(1, $playCount)) { throw "Play run $Run not found." }

# An explicit operator pairing can corroborate the startup state only. It
# cannot prove what was active later. Preserve the observed generation field.
$companionStartup = $null
if ($PSBoundParameters.ContainsKey('CompanionStdout')) {
    if ($playCount) { throw 'CompanionStdout requires an unwrapped direct log, not a launcher session.' }
    $stdoutPath = Get-LocalPath $CompanionStdout $false
    $stem = [IO.Path]::GetFileNameWithoutExtension($path)
    if ([IO.Path]::GetDirectoryName($stdoutPath) -ine [IO.Path]::GetDirectoryName($path) -or
        [IO.Path]::GetFileName($stdoutPath) -ine ($stem + '-out.log')) {
        throw 'CompanionStdout must be the same capture name with -out.log, in the same directory.'
    }
    $starts = 0
    $reader = [IO.File]::OpenText($stdoutPath)
    try {
        if ($reader.BaseStream.Length -gt 1MB) { throw 'CompanionStdout is not a small startup log.' }
        while ($null -ne ($line = $reader.ReadLine())) {
            $line = ($line -replace '\x1b\[[0-9;]*[A-Za-z]', '').Trim()
            if ($line -match '^\[launcher\]|times between presents over |frame sample |frame generation:|draws/frame') {
                throw 'Mixed or ambiguous CompanionStdout events.'
            }
            if ($line -match 'frame generation.*\bat the start\b') {
                if ($line -notmatch "^(?:\[stdout\]\s*)?(?:dlss\s+)?frame generation off at the start(?:; changed in the layer's menu, made at the first present it is on for)?$") {
                    throw 'Unknown CompanionStdout startup state.'
                }
                $starts++
            }
        }
    } finally { $reader.Dispose() }
    if ($starts -ne 1) { throw 'Need exactly one explicit CompanionStdout startup state.' }
    $companionStartup = 'off'
}

$play = 0
$active = $playCount -eq 0
$render = $outputSize = $generation = 'unknown'
$context = $windowContext = $firstRequest = 'unknown'
$contextSeen = $requestSeen = $false
$windowFgPositive = $false
$fgPositiveWindows = 0
$entered = $exact
$ordinal = 0
$rawMode = $false
# Only the emitted stderr target or its stripped spelling. UTC is not a frame clock.
$origin = '\A(?:\[stderr\] +)?(?:\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z +INFO +)?'
$record = $origin + '(?:(?:larp_gpu::)?host: *)?'
# dlss.rs logs the selected backend when it creates a FidelityFX context.
# Its first dispatch request is DEBUG and precedes backend execution.
$backend = '("(?:FSR|XeSS|DLSS)"|FSR|XeSS|DLSS)'
$size = '((?:0|[1-9][0-9]{0,9})x(?:0|[1-9][0-9]{0,9}))'
$number = '-?[0-9]{1,39}(?:\.[0-9]{1,50})?(?:[eE][+-]?[0-9]{1,3})?'
$contextHead = $origin + '(?:larp_gpu::)?dlss: +upscaler: the title made its FidelityFX context\b'
$contextLine = $contextHead + ' upscaler=' + $backend + ' flags=0x[0-9a-f]{1,8} hdr=(?:true|false)' +
    ' depth_inverted=(?:true|false) auto_exposure=(?:true|false) max_render=' + $size + ' max_upscale=' + $size + '\z'
$debugOrigin = $origin.Replace('INFO', 'DEBUG')
$destroyed = $debugOrigin + '(?:larp_gpu::)?dlss: +upscaler: the title destroyed its FidelityFX context\z'
$requestHead = $debugOrigin + "(?:larp_gpu::)?dlss: +upscaler: the title's first upscaler dispatch\b"
$requestLine = $requestHead + " render=$size upscale=$size jitter=$number $number motion_scale=$number $number" +
    " frame_ms=$number pre_exposure=$number" + ' reset=(?:true|false) exposure_given=(?:true|false) upscaler=' + $backend + '\z'
$discarded = $elapsed = $frames = $shown = 0L
$allShown = $true
$rawCount = $roundedCount = 0L
$values = [Collections.Generic.List[long]]::new()
$draws = [Collections.Generic.List[double]]::new()
$gpu = [Collections.Generic.List[double]]::new()
$selected = @{}
$pending = @{}
$hitches = [Collections.Generic.List[long]]::new()
$prep = $wait = $totalPrep = $totalWait = 0.0
$splitFrames = 0L
$sawHitches = $false
$detail = '[a-z][a-z0-9_]*=[0-9]{1,20}(?:\.[0-9]{1,2})?'
$exactHitch = $record.Replace('INFO', 'WARN') + 'hitch: frame interval exceeded threshold dt_ms=([0-9]{1,7}\.[0-9])' +
    "(?: $detail)* prep_ms=([0-9]{1,17}\.[0-9])(?: $detail)* gpu_wait_ms=([0-9]{1,17}\.[0-9])(?: $detail)*\z"

$reader = [IO.File]::OpenText($path)
try {
    while ($null -ne ($line = $reader.ReadLine())) {
        if ($line.IndexOf([char]27) -ge 0) { $line = $line -creplace $color, '' }
        if ($line -cmatch $launcherCopy) { throw 'Launcher Copy text is not a raw log. Use the original launcher log file.' }
        if ($line.StartsWith('[launcher]', [StringComparison]::Ordinal)) {
            if ($line -cmatch $startPlay) {
                if ($active) { break }
                $play++
                $active = $play -eq $Run
            } elseif ($active -and $line -cmatch $endPlay) {
                break
            }
            continue
        }
        if (!$active) { continue }
        $line = $line -replace '\x1b\[[0-9;]*[A-Za-z]', ''
        if ($line.Contains('upscaler: the title')) {
            if ($line -cmatch $contextHead -or $line -cmatch $destroyed) {
                $context = 'unknown'
                if ($line -cmatch $contextLine -and (Test-ContextSizes $Matches[2] $Matches[3])) {
                    $context = $Matches[1].Trim([char]34)
                }
                if ($contextSeen -and $windowContext -cne $context) { $windowContext = 'mixed' }
                else { $windowContext = $context }
                $contextSeen = $true
            } elseif ($line -cmatch $requestHead) {
                if ($requestSeen) { $firstRequest = 'mixed' }
                elseif ($line -cmatch $requestLine -and (Test-ContextSizes $Matches[1] $Matches[2])) {
                    $firstRequest = $Matches[3].Trim([char]34) + ' ' + $Matches[1] + '->' + $Matches[2]
                }
                $requestSeen = $true
            }
        }
        if ($line -match '\bmax_render=(\d+x\d+)\s+max_upscale=(\d+x\d+)') {
            $render = $Matches[1]; $outputSize = $Matches[2]
        }
        if ($line -match '\b(MVFG|FSR|DLSS) frame generation: on, .*?\(([2-4]x)\)') {
            $generation = $Matches[1] + ' ' + $Matches[2]
        } elseif ($line -match 'XeSS frame generation: generating\s+shown=([2-4])\b') {
            $generation = 'XeSS ' + $Matches[1] + 'x'
        } elseif ($line -match 'XeSS frame generation: its swap chain presents\b') {
            $generation = 'XeSS pending'
        } elseif ($line -match "frame generation: off\b|frame generation: .*frames are presented as they are|XeSS frame generation: .*presenting without it" -or
                  ($generation -eq 'unknown' -and $line -match 'frame generation off at the start')) {
            $generation = 'off'
        }
        if ($generation -notin 'off', 'unknown') { $windowFgPositive = $true }

        if ($exact) {
            if ($line -match '\bframe sample\b|\bintervals_us=' -and
                ($line -cnotmatch ($record + 'frame sample shown=[0-9]{1,20} .*?\bintervals_us=\[[0-9, ]+\]\z') -or
                 [regex]::Matches($line, '\b(?:shown|intervals_us)=').Count -ne 2)) {
                throw 'Malformed frame sample in exact range.'
            }
            if ($line -match '\btimes between presents\b|\btotal interval\b' -and
                $line -cnotmatch ($record + 'times between presents over [0-9]+ frames: shortest [0-9]{1,7}\.[0-9] ms(?:, [^;]+; change from one to the next: [^;]+)?; total interval [0-9]+ us\z')) {
                throw 'Malformed timing record in exact range.'
            }
        }
        if ($line -match 'hitch: frame interval exceeded threshold\b') {
            if ($exact) {
                # Zero is impossible at a positive threshold. Keep it as a
                # marker so even a surplus malformed record vetoes the split.
                if ($pending.Count -or [regex]::Matches($line, '\b(?:dt_ms|prep_ms|gpu_wait_ms)=').Count -ne 3 -or
                    $line -cnotmatch $exactHitch) {
                    $hitches.Add(0)
                } elseif ([long]($Matches[2].Replace('.', '')) -gt 184467440737095520L -or
                          [long]($Matches[3].Replace('.', '')) -gt 184467440737095520L) {
                    # u64::MAX microseconds formatted as tenths of a ms.
                    $hitches.Add(0)
                } else {
                    $hitches.Add([long]($Matches[1].Replace('.', '')) * 100L)
                    $prep += [double]$Matches[2]
                    $wait += [double]$Matches[3]
                }
            } elseif ($line -match '\bdt_ms=(\d+(?:\.\d+)?)\b.*?\bprep_ms=(\d+(?:\.\d+)?)\b.*?\bgpu_wait_ms=(\d+(?:\.\d+)?)\b') {
                $hitches.Add([long](1000.0 * [double]$Matches[1]))
                $prep += [double]$Matches[2]
                $wait += [double]$Matches[3]
            }
        } elseif ($line -match '\bframe sample ') {
            if ($pending.Count) { throw 'Duplicate or out-of-order frame sample before host line.' }
            $pending.sample = $true
            # Older XeSS proxies only advanced shown for the base Present.
            # Keep the raw field for validation even when output is unknown.
            if ($generation -like 'XeSS *' -or $line -cmatch '\bshown_complete=') {
                $pending.shownIncomplete = $line -cnotmatch '\bshown_complete=true(?=\s|,|$)' -or
                    [regex]::Matches($line, '\bshown_complete=').Count -ne 1
            }
            if ($line -cmatch '\bintervals_us=\[([0-9]{1,10}(?:, *[0-9]{1,10})*)\]') {
                $samples = [long[]]($Matches[1] -split ', *')
                $stats = $samples | Measure-Object -Minimum -Maximum -Sum
                if ($stats.Minimum -gt 0 -and $stats.Maximum -le [uint32]::MaxValue) {
                    $pending.values = $samples
                    $pending.countFrames = $samples.Length
                    $pending.us = [long]$stats.Sum
                    [uint64]$countShown = 0
                    if ($line -cmatch '\bshown=([0-9]{1,20})(?=\s|,|$)' -and
                        [uint64]::TryParse($Matches[1], [ref]$countShown)) {
                        $pending.shown = $countShown
                    }
                }
            }
        } elseif ($line.Contains('times between presents over ') -and $line.Contains('total interval')) {
            if ($pending.ContainsKey('timing')) { throw 'Duplicate interval window before host line.' }
            # A broken explicit total invalidates even a plausible raw sample. Defer
            # the missing-timing error until its host line: a truncated tail is not a window.
            [uint64]$n = 0
            [uint64]$us = 0
            if ($line -cnotmatch 'times between presents over ([1-9][0-9]{0,19}) frames: .*total interval ([1-9][0-9]{0,19}) us\b' -or
                ![uint64]::TryParse($Matches[1], [ref]$n) -or ![uint64]::TryParse($Matches[2], [ref]$us)) {
                $pending = @{timing = $true}
                continue
            }
            if ($exact) {
                if ($n -lt 2 -or $n -gt [int]::MaxValue -or $us -lt $n -or $us -gt [decimal]$n * [uint32]::MaxValue) {
                    throw 'Invalid N or total interval in exact range.'
                }
                if ($pending['sample'] -and (!$pending.ContainsKey('shown') -or
                    $pending['countFrames'] -ne $n -or $pending['us'] -ne $us)) {
                    throw 'Frame sample mismatch in exact range.'
                }
                if ($pending['sample'] -and !(Test-SampleRanks $line $pending['values'])) {
                    throw 'Frame sample rank mismatch in exact range.'
                }
                $pending.hitchSummary = $line
            }
            if ($pending['countFrames'] -ne $n -or $pending['us'] -ne $us) {
                $pending.Remove('values')
                $pending.Remove('shown')
            }
            $pending.timing = $true
            $pending.countFrames = $n
            $pending.us = $us
        } elseif ($line -cmatch '(?:^|\s)(?:larp_gpu::)?host:\s*(.*)') {
            # Like frame-report.py, require a full native headline. Other messages
            # from the same tracing target must not consume pending timings.
            $headline = $Matches[1]
            if ($headline -cnotmatch ' fps,|ms/frame|draws/frame') { continue }
            if ($exact -and $line -cnotmatch ($origin + '(?:larp_gpu::)?host:')) {
                throw 'Malformed host record in exact range.'
            }
            [uint64]$countDraws = 0
            if ($headline -cnotmatch '\A([0-9]{1,10}(?:\.[0-9])?) fps, [0-9]{1,20}(?:\.[0-9])? ms/frame(?: \([^()\r\n]*\))?, ([0-9]{1,20}) draws/frame\b' -or
                [double]$Matches[1] -gt [uint32]::MaxValue -or ![uint64]::TryParse($Matches[2], [ref]$countDraws)) {
                if ($entered) { throw 'Malformed host headline interrupted a contiguous measurement.' }
                $windowFgPositive = $generation -notin 'off', 'unknown'
                $windowContext = $context
                $pending = @{}
                $hitches.Clear()
                $prep = $wait = 0.0
                continue
            }
            # The host line covers a last-second snapshot. Use only its draws as
            # an entry gate, never as a mid-route filter that could hide stalls.
            $d = [double]$countDraws
            if ($exact) {
                # cardzones::times is latched: a missing sample must not silently become summary-only.
                if (!$pending['timing'] -or ($ordinal -and $rawMode -ne $pending.ContainsKey('sample'))) {
                    throw 'Missing timing or inconsistent frame sample coverage in exact range.'
                }
                $rawMode = $pending.ContainsKey('sample')
                $ordinal++
            } elseif ($d -ge $MinDraws) { $entered = $true }
            if ($entered) {
                if (!$pending['us']) { throw 'Missing complete frame timing (intervals_us or N and total interval).' }
                $n = $pending.countFrames
                $us = $pending.us
                if (($exact -and $ordinal -lt $FirstWindow) -or (!$exact -and $discarded -lt 1e6 * $Warmup)) {
                    $discarded += $us
                } else {
                    $frames += $n
                    $elapsed += $us
                    $draws.Add($d)
                    if ($windowFgPositive) { $fgPositiveWindows++ }
                    if ($headline -cmatch '(?:^|\s)([0-9]{1,20}(?:\.[0-9])?) ms on the GPU\b') { $gpu.Add([double]$Matches[1]) }
                    foreach ($entry in @{render=$render; output=$outputSize; generation=$generation; upscalerContext=$windowContext}.GetEnumerator()) {
                        if (!$selected.ContainsKey($entry.Key)) { $selected[$entry.Key] = $entry.Value }
                        elseif ($selected[$entry.Key] -ne $entry.Value) { $selected[$entry.Key] = 'mixed' }
                    }
                    if ($pending.ContainsKey('shown') -and !$pending['shownIncomplete']) { $shown += $pending.shown }
                    else { $allShown = $false }

                    # dt_ms is rounded to tenths of a millisecond. Sparse threshold
                    # records are never extrapolated to all frames or added twice.
                    $haveHitches = $hitches.Count -eq $n -and !$hitches.Contains(0) -and
                        [Math]::Abs(($hitches | Measure-Object -Sum).Sum - $us) -le 50.0 * $n
                    if ($exact -and $hitches.Count) {
                        $sawHitches = $true
                        if ($haveHitches) { $haveHitches = Test-HitchTiming $pending ($hitches.ToArray()) }
                    }
                    if ($haveHitches) {
                        $splitFrames += $n
                        $totalPrep += $prep
                        $totalWait += $wait
                    }
                    if ($pending.ContainsKey('values')) {
                        $values.AddRange($pending.values)
                        $rawCount += $n
                    } elseif ($haveHitches) {
                        $values.AddRange($hitches)
                        $roundedCount += $n
                    }
                    if (($exact -and $ordinal -eq $lastWindow) -or (!$exact -and $Seconds -and $elapsed -ge 1e6 * $Seconds)) { break }
                }
            }
            $windowFgPositive = $generation -notin 'off', 'unknown'
            $windowContext = $context
            $pending = @{}
            $hitches.Clear()
            $prep = $wait = 0.0
        }
    }
} finally { $reader.Dispose() }
if ($exact -and $draws.Count -ne $WindowCount) { throw 'Incomplete exact window range in this run.' }
if (!$frames) { throw 'No complete measurement windows. Check the run, draw threshold and warmup.' }
if (!$exact -and $elapsed -lt 1e6 * $Seconds) { throw 'Not enough time for the requested window. Use -Seconds 0 for the remainder.' }

$coverage = if ($values.Count -ne $frames) { 'incomplete' } elseif ($roundedCount) { 'rounded-hitch' } else { 'full' }
$snapshot = $draws | Measure-Object -Average -Minimum -Maximum
$now = [DateTime]::UtcNow
$selectionMode = 'elapsed'
$selectedFirst = $selectedLast = $requestedCount = $null
$requestedDraws = $MinDraws
$requestedWarmup = $Warmup
$requestedSeconds = $Seconds
if ($exact) {
    $selectionMode = 'exact-windows'
    $selectedFirst = $FirstWindow
    $selectedLast = $lastWindow
    $requestedCount = $WindowCount
    $requestedDraws = $requestedWarmup = $requestedSeconds = $null
}
$result = [ordered]@{
    schema = $schema
    tag = $Tag
    analyzedUtc = $now.ToString('o')
    run = $Run
    selectionMode = $selectionMode
    firstWindow = $selectedFirst
    lastWindow = $selectedLast
    windowCount = $requestedCount
    minDraws = $requestedDraws
    warmup = $requestedWarmup
    discardedSeconds = $discarded / 1e6
    requestedSeconds = $requestedSeconds
    seconds = $elapsed / 1e6
    windows = $draws.Count
    frames = $frames
    render = $selected.render
    output = $selected.output
    upscalerContext = $selected.upscalerContext
    firstDispatchRequest = $firstRequest
    effectiveUpscaler = 'unknown'
    generation = $selected.generation
    generationPositiveWindows = $fgPositiveWindows
    baseFps = [Math]::Round(1e6 * $frames / $elapsed, 2)
    # This counter measures accepted presents + reported extras, not scanout.
    shownFps = $null
    rawCoverage = $coverage
    rawFrames = $rawCount
    roundedFrames = $roundedCount
    p50ms = $null
    p95ms = $null
    p99ms = $null
    onePercentLow = $null
    maxMs = $null
    prepMs = $null
    gpuWaitMs = $null
    gpuMs = $null
    draws = [Math]::Round($snapshot.Average, 2)
    drawsMin = $snapshot.Minimum
    drawsMax = $snapshot.Maximum
}
if ($exact) {
    $result['hitchCoverage'] = 'none'
    if ($splitFrames -eq $frames) { $result['hitchCoverage'] = 'complete' }
    elseif ($sawHitches) { $result['hitchCoverage'] = 'incomplete' }
}
if ($null -ne $companionStartup) {
    $result['startupGeneration'] = $companionStartup
    $result['startupSource'] = 'operator-paired-stdout'
}
if ($allShown) { $result.shownFps = [Math]::Round(1e6 * $shown / $elapsed, 2) }
if ($splitFrames -eq $frames) {
    $result.prepMs = [Math]::Round($totalPrep / $frames, 3)
    $result.gpuWaitMs = [Math]::Round($totalWait / $frames, 3)
}
if ($gpu.Count -eq $draws.Count) {
    $result.gpuMs = [Math]::Round(($gpu | Measure-Object -Average).Average, 3)
}
if ($coverage -ne 'incomplete') {
    $sorted = $values.ToArray()
    [Array]::Sort($sorted)
    $result.p50ms = Get-Percentile $sorted 0.50
    $result.p95ms = Get-Percentile $sorted 0.95
    $result.p99ms = Get-Percentile $sorted 0.99
    $result.maxMs = $sorted[-1] / 1000.0
    if ($frames -ge 100) {
        $slow = [int][Math]::Ceiling($frames / 100.0)
        $tail = $sorted[($frames - $slow)..($frames - 1)] | Measure-Object -Average
        $result.onePercentLow = [Math]::Round(1e6 / $tail.Average, 2)
    }
}
if ($ReportDir) {
    $name = 'bench-{0}-{1}-{2}.json' -f $now.ToString('yyyyMMddHHmmssfffffff', [CultureInfo]::InvariantCulture), [Guid]::NewGuid().ToString('N'), $Tag
    $bytes = [Text.UTF8Encoding]::new($false).GetBytes(($result | ConvertTo-Json))
    $stream = [IO.File]::Open((Join-Path $ReportDir $name), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
}
[pscustomobject]$result
