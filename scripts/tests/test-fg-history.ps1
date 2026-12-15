# Windows PowerShell 5.1 and pwsh; only synthetic logs.
$ErrorActionPreference = 'Stop'
$bench = Join-Path $PSScriptRoot '..\bench.ps1'
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka-fg-history-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
$utf8 = [Text.UTF8Encoding]::new($true)
$checks = 0
function Check($a,$b,[string]$name) {
 if ($a -cne $b) { throw "$name expected <$b> got <$a>" }
 $script:checks++
}
$off='frame generation off at the start'
$on='FSR frame generation: on, 1 generated to each frame of the title (2x)'
$stop='FSR frame generation: off'
$f=@('frame sample shown=2 intervals_us=[500000, 500000]', 'host: 2 fps, 500 ms/frame, 4000 draws/frame')
$opts=@{ Warmup=0; Seconds=0; MinDraws=0 }
function Analyze([string]$id,[string[]]$lines,[int]$warmup=0) {
 $path=Join-Path $root "$id.log"
 [IO.File]::WriteAllLines($path,$lines,$utf8)
 & $bench -AnalyzeLog $path -ReportDir $root -Tag $id -Warmup $warmup -Seconds 0 -MinDraws 0
}
try {
 $a=Analyze clean (@($off)+$f+$f)
 $b=Analyze mid (@($off)+$f+@($on,$stop)+$f)
 Check $a.generation 'off' 'clean snapshot'
 Check $b.generation 'off' 'end snapshot remains backwards compatible'
 Check $a.shownFps $b.shownFps 'same accepted presents not proof'
 Check $a.baseFps $b.baseFps 'base rates unchanged'
 Check $a.generationPositiveWindows 0 'no observed positive in clean'
 Check $b.generationPositiveWindows 1 'positive hidden within second window'
 $c=& $bench -Compare clean,mid -ReportDir $root -WarningAction SilentlyContinue
 Check (($c.warnings -join ' ') -match 'within a measurement window labelled off') $true 'comparison flags'
 $d=Analyze warm (@($on,$stop)+$f+$f) 1
 Check $d.generationPositiveWindows 0 'ignore positive only in excluded warmup'
 $e=Analyze cross (@($on)+$f+@($stop)+$f) 1
 Check $e.generationPositiveWindows 1 'state crosses from discarded window'
 $xefg='XeSS frame generation: its swap chain presents'
 $g=Analyze pending (@($off,$xefg,$stop)+$f)
 Check $g.generationPositiveWindows 1 'initialization pending is not proof of off'
} finally {
 if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
     $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
     foreach($file in Get-ChildItem -LiteralPath $root -File){[IO.File]::Delete($file.FullName)}
     [IO.Directory]::Delete($root)
 }
}
Write-Host "Frame generation history: $checks checks passed."
