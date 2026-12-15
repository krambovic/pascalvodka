# Synthetic parity for complete route segments, Windows PowerShell 5.1 and pwsh.
$ErrorActionPreference = 'Stop'
$bench = Join-Path $PSScriptRoot '..\bench.ps1'
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$root = Join-Path $temp ('vodka-route-draw-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($root)
$utf8 = [Text.UTF8Encoding]::new($true)
$start = "[launcher] Play $([char]0x2022) synthetic.exe"
function Window([int]$Frames,[int]$Draws) {
    "times between presents over $Frames frames: median 50.0; total interval 1000000 us"
    "host: $Frames fps, 50 ms/frame, $Draws draws/frame"
}
$checks = 0
try {
    foreach ($draws in 2600, 2400) {
        $path = Join-Path $root "synthetic-$draws.log"
        $lines = @($start) + @(Window 20 3000) + @(Window 10 $draws)
        [IO.File]::WriteAllLines($path, [string[]]$lines, $utf8)
        foreach ($gate in 0, 2500) {
            $r = & $bench -AnalyzeLog $path -MinDraws $gate -Warmup 0 -Seconds 0
            if ($r.windows -ne 2 -or $r.frames -ne 30 -or $r.baseFps -ne 15 -or $r.drawsMin -ne $draws) {
                throw "A matched slow window was lost with draws=$draws gate=$gate"
            }
            $checks++
        }
    }
} finally {
    if ((Test-Path -LiteralPath $root) -and (Resolve-Path -LiteralPath $root).ProviderPath -eq $root -and
        $root.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        foreach ($file in Get-ChildItem -LiteralPath $root -File -Filter 'synthetic-*.log') { [IO.File]::Delete($file.FullName) }
        [IO.Directory]::Delete($root)
    }
}
Write-Host "Scored route draw coverage: $checks checks passed."
