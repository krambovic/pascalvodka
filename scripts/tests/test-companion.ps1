# Windows PowerShell 5.1 and pwsh: direct-capture startup metadata only.
# Each fixture is disposable, and no existing input is overwritten.
$ErrorActionPreference = 'Stop'
$bench = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\bench.ps1')).ProviderPath
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka-direct-' + [guid]::NewGuid().ToString('N'))
$checks = 0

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
function Fixture([string]$Name, [string[]]$Lines) {
    $file = Join-Path $root $Name
    $bytes = [Text.UTF8Encoding]::new($false).GetBytes(($Lines -join [Environment]::NewLine))
    $stream = [IO.File]::Open($file, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
    $file
}
function Pair([string]$Stem, [string[]]$Records) {
    $log = Fixture ($Stem + '.log') $timing
    $stdout = Fixture ($Stem + '-out.log') $Records
    & $bench -AnalyzeLog $log -CompanionStdout $stdout @all
}
$all = @{ Warmup = 0; Seconds = 0; MinDraws = 0 }
$off = "dlss           frame generation off at the start; changed in the layer's menu, made at the first present it is on for"
$on = 'FSR frame generation: on, 1 generated to each frame of the title (2x)'
$timing = @(
    'max_render=1120x624 max_upscale=1920x1080'
    'times between presents over 2 frames: shortest 80.0 ms; total interval 200000 us'
    'host: 10.0 fps, 100.0 ms/frame (1.0 ms preparing; 2.0 ms on the GPU), 4000 draws/frame'
)
[void](New-Item -ItemType Directory -Path $root)
try {
    $a = Fixture 'direct.log' $timing
    $b = Fixture 'direct-out.log' @('frame generation by MVFG available: at most 3 generated', $off)
    $before = (Get-FileHash -LiteralPath $b).Hash
    $single = & $bench -AnalyzeLog $a @all
    Check ($single.PSObject.Properties.Name -contains 'startupGeneration') $false 'no auto discovery'
    $paired = & $bench -AnalyzeLog $a -CompanionStdout $b -ReportDir $root -Tag A @all
    Check $paired.generation 'unknown' 'startup is not active state'
    Check $paired.startupGeneration 'off' 'explicit startup only'
    Check $paired.startupSource 'operator-paired-stdout' 'provenance'
    Check $paired.frames $single.frames 'frames unchanged'
    Check $paired.baseFps $single.baseFps 'base rate unchanged'
    Check $paired.shownFps $null 'no guessed displayed rate'
    Check (Get-FileHash -LiteralPath $b).Hash $before 'companion unchanged'
    $null = & $bench -AnalyzeLog $a -CompanionStdout $b -ReportDir $root -Tag B @all
    $comp = & $bench -Compare A,B -ReportDir $root 3>$null
    Check (($comp.warnings -join ' ') -match 'generation') $true 'two unknown modes are not matched'
    $changed = Fixture 'change.log' (@($on) + $timing)
    $c = Fixture 'change-out.log' @($off)
    $event = & $bench -AnalyzeLog $changed -CompanionStdout $c @all
    Check $event.generation 'FSR 2x' 'runtime event takes precedence'
    Check $event.startupGeneration 'off' 'startup remains distinct'
    Reject { & $bench -AnalyzeLog $a -CompanionStdout $c @all } 'same capture name'
    Reject { & $bench -AnalyzeLog $a -CompanionStdout $a @all } 'same capture name'
    Reject { Pair 'empty' @('available only') } 'exactly one'
    Reject { Pair 'two' @($off, $off) } 'exactly one'
    Reject { Pair 'other' @('frame generation on at the start') } 'unknown'
    Reject { Pair 'active' @($off, $on) } 'ambiguous'
    Reject { Pair 'timed' (@($off) + $timing) } 'ambiguous'
    Reject { Pair 'mixed' @("[launcher] Play $([char]0x2022) synthetic.exe", $off) } 'ambiguous'
    Reject { Pair 'huge' @($off, ('x' * 1048577)) } 'small startup'
    $wrap = Fixture 'launcher.log' (@("[launcher] Play $([char]0x2022) synthetic.exe") + $timing)
    $out = Fixture 'launcher-out.log' @($off)
    Reject { & $bench -AnalyzeLog $wrap -CompanionStdout $out @all } 'direct log'
    $stream = [IO.File]::Open($b, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
    $stream.Dispose()
    $checks++
} finally {
    # No recursion. Only our private, newly created fixture directory.
    if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        foreach ($file in Get-ChildItem -LiteralPath $root -File) {
            if ($file.Extension -in '.log', '.json') { [IO.File]::Delete($file.FullName) }
        }
        [IO.Directory]::Delete($root)
    }
}
Write-Host "Direct startup metadata: $checks checks passed."
