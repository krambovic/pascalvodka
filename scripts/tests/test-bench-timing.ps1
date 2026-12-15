# Synthetic windows only. Windows PowerShell 5.1 and pwsh; no launcher or game.
$ErrorActionPreference = 'Stop'
$bench = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\bench.ps1')).ProviderPath
$temp = Join-Path ([IO.Path]::GetTempPath()) ('vodka-timing-' + [guid]::NewGuid().ToString('N') + '.log')
$checks = 0

function Check($Actual, $Expected, [string]$Label) {
    if ($Expected -cne $Actual) { throw "$Label expected <$Expected>, got <$Actual>" }
    $script:checks++
}
function Analyze([string[]]$Lines) {
    [IO.File]::WriteAllLines($temp, $Lines, [Text.UTF8Encoding]::new($false))
    & $bench -AnalyzeLog $temp -Warmup 0 -Seconds 0 -MinDraws 0
}
function Reject([string[]]$Lines) {
    try { $null = Analyze $Lines } catch {
        if ($_.Exception.Message -notmatch 'Missing complete frame timing') { throw }
        $script:checks++
        return
    }
    throw "Accepted an invalid frame timing."
}

$headline = 'host: 10.1 fps, 99.0 ms/frame, 4000 draws/frame'
$raw = 'frame sample shown=2 intervals_us=[100000, 100000]'
$timing = 'times between presents over 2 frames: median 50.0; total interval 200000 us'
try {
    # Invalid explicit timing is not rescued by a plausible-looking raw sample.
    foreach ($value in '0', '-1', '1.5', 'NaN', '', '18446744073709551616', ('9' * 320), ('9' * 5000)) {
        foreach ($bad in @($timing.Replace('2 frames', "$value frames"), $timing.Replace('200000 us', "$value us"))) {
            Reject @($bad, $headline)
            Reject @($raw, $bad, $headline)
        }
    }

    # Legacy logs with no explicit total are different from malformed totals.
    $legacy = Analyze @($raw, 'times between presents over 2 frames: median 100.0 ms', $headline)
    Check $legacy.baseFps 10 'legacy raw-only rate'
    Check $legacy.shownFps 10 'legacy shown rate'
    Check $legacy.p95ms 100 'legacy distribution'
    $intel = 'XeSS frame generation: its swap chain presents multiplier=2'
    $gen = 'XeSS frame generation: generating shown=2'
    $mixed = 'frame sample shown=3 shown_complete=true intervals_us=[100000, 100000]'
    Check (Analyze @($intel, $raw, $timing, $headline)).shownFps $null 'legacy XeSS pending'
    Check (Analyze @($intel, $gen, $raw, $timing, $headline)).shownFps $null 'legacy XeSS active'
    $row = Analyze @($intel, $gen, $mixed, $timing, $headline)
    Check $row.shownFps 15 'XeSS reported pictures'
    Check $row.baseFps 10 'XeSS base unchanged'
    foreach ($marker in 'false', 'truex', 'true shown_complete=true') {
        $row = Analyze @($intel, $gen, $mixed, $timing, $headline, $mixed.Replace('true', $marker), $timing, $headline)
        Check $row.shownFps $null 'incomplete XeSS window excludes output'
        Check $row.baseFps 10 'incomplete XeSS window retains base'
    }
    $tail = Analyze @($timing, $headline, $raw, $timing.Replace('200000 us', '0 us'))
    Check $tail.windows 1 'truncated final interval has no host line'

    # Reject invalid u32 interval tokens. A good summary still supplies base FPS.
    foreach ($value in '0', '-1', '1.5', 'NaN', '', '4294967296', ('9' * 320), ('9' * 5000)) {
        $invalid = "frame sample shown=2 intervals_us=[100000, $value]"
        Reject @($invalid, $headline)
        $base = Analyze @($invalid, $timing, $headline)
        Check $base.baseFps 10 'summary-only base FPS'
        Check $base.p95ms $null 'bad raw rejected'
        Check $base.shownFps $null 'unpaired shown rejected'
    }
    foreach ($value in '1.5', '1e1', '18446744073709551616', 'Some(2', ('9' * 5000)) {
        $row = Analyze @("frame sample shown=$value intervals_us=[100000, 100000]", $timing, $headline)
        Check $row.shownFps $null 'no partial shown token'
        Check $row.baseFps 10 'unrelated shown token does not affect timing'
    }
    $edge = Analyze @('frame sample shown=2 intervals_us=[1, 4294967295]', $headline)
    Check $edge.maxMs 4294967.295 'u32 upper bound accepted'
    $edge = Analyze @($timing.Replace('200000 us', '18446744073709551615 us'), $headline)
    Check $edge.frames 2 'u64 upper bound accepted'

    # Invalid headlines cannot lend a pending sample or hitch to a later window.
    $badHeads = @(
        $headline.Replace('10.1', '4294967296')
        $headline.Replace('4000', '18446744073709551616')
        'host: 10.1 fps, 99.0 ms/frame'
        'host: 10.1 fps, ???, 4000 draws/frame'
    )
    foreach ($value in '...', '1.2.3', '-1', 'NaN', '1e9', ('9' * 320), ('9' * 5000)) {
        foreach ($token in '10.1', '99.0', '4000') { $badHeads += $headline.Replace($token, $value) }
    }
    foreach ($bad in $badHeads) {
        Reject @($raw, $timing, $bad, $headline)
        $next = Analyze @($raw, $timing, $bad, $timing.Replace('200000 us', '500000 us'), $headline)
        Check $next.baseFps 4 'clean next window'
        Check $next.p95ms $null 'no inherited raw sample'
        try {
            $null = Analyze @($timing, $headline, $timing, $bad, $timing, $headline)
            throw 'Skipped a broken measurement window.'
        } catch {
            if ($_.Exception.Message -notmatch 'Malformed host headline') { throw }
            $checks++
        }
    }

    $prefix = '[stderr] 2026-12-14T15:00:00.000000Z INFO larp_gpu::host: '
    $native = '9.0 fps, 111.1 ms/frame (1.0 ms preparing: copies 0.1 ms 1.0 MB; 2.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 4200 draws/frame; dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions'
    $row = Analyze @(($prefix + $raw), ($prefix + $timing), ($prefix + 'some other report'), ($prefix + $native))
    Check $row.baseFps 10 'native timing'
    Check $row.draws 4200 'native draws'
    Check $row.gpuMs 2 'native snapshot'
    foreach ($value in '1.2.3', '-1', 'NaN', '...', '1e9', ('9' * 5000)) {
        $row = Analyze @($timing, ($prefix + $native.Replace('2.0 ms on', "$value ms on")))
        Check $row.gpuMs $null 'no partial GPU reading'
        Check $row.baseFps 10 'independent timing preserved'
    }
    $hitch = 'hitch: frame interval exceeded threshold dt_ms=100.0 prep_ms=2.0 gpu_wait_ms=0.0'
    $row = Analyze @($hitch, $hitch, $badHeads[0], $timing, $headline)
    Check $row.p95ms $null 'no inherited hitches'
} finally {
    if ([IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
}
Write-Host "Benchmark timing: $checks checks passed."
