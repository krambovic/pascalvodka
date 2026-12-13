#Requires -Version 7.2
# Run from the primary checkout inside Invoke-VodkaExclusive. Use the linked
# larp-gpu --profile test executable and its previously reviewed SHA-256.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$TestExe,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$TestSha256
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
if ($env:VODKA_AGENT -ne 'codex' -or $PWD.Path -ne $root -or !$env:VODKA_BENCH -or !$env:CARGO_TARGET_DIR) {
    throw 'Use the primary checkout and the shared exclusive helper.'
}
$test = Get-Item -LiteralPath $TestExe
$deps = (Resolve-Path -LiteralPath (Join-Path $env:CARGO_TARGET_DIR 'debug\deps')).Path
if ($test.DirectoryName -ne $deps -or $test.Name -notmatch '^larp_gpu-[a-f0-9]{16}\.exe$') {
    throw 'Only the linked larp-gpu library test executable is allowed.'
}
$bench = (Resolve-Path -LiteralPath $env:VODKA_BENCH).Path
if ($bench -ne (Join-Path $env:VODKA_PARALLEL 'codex\bench') -or $bench.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Expected a separate Codex scratch directory.'
}
$stage = Join-Path $bench ('proxy-smoke-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $stage)
Write-Host "Isolated fixture: $stage"

function Check-Hash([string]$File, [string]$Digest) {
    if ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne $Digest) {
        throw "Unexpected SHA-256: $File"
    }
}
function Stage-File([string]$File, [string]$Name, [string]$Digest) {
    Check-Hash $File $Digest
    $dest = Join-Path $stage $Name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
    [IO.File]::Copy($File, $dest, $false)
    Check-Hash $dest $Digest
}
function Invoke-Fixture([string]$Program, [string]$Arguments, [int]$Seconds) {
    $info = [Diagnostics.ProcessStartInfo]::new($Program, $Arguments)
    $info.WorkingDirectory = $stage
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($key in @($info.Environment.Keys)) {
        if ($key -match '^(LARP_|MESHEMU_|PASCALVODKA_)') { [void]$info.Environment.Remove($key) }
    }
    $info.Environment['LARP_MESH_CORNER'] = '1'
    $info.Environment['LARP_CACHE_DIR'] = Join-Path $stage 'cache'
    $child = [Diagnostics.Process]::Start($info)
    try {
        $stdout = $child.StandardOutput.ReadToEndAsync()
        $stderr = $child.StandardError.ReadToEndAsync()
        if (!$child.WaitForExit($Seconds * 1000)) {
            $child.Kill($true)
            [void]$child.WaitForExit(5000)
            throw "Fixture timed out after $Seconds seconds."
        }
        if (!$stdout.Wait(3000) -or !$stderr.Wait(3000)) { throw 'Fixture output did not close.' }
        Write-Host $stderr.Result
        Write-Host $stdout.Result
        if ($child.ExitCode -ne 0) { throw "Fixture exited with $($child.ExitCode)." }
        return $stdout.Result
    } finally {
        $child.Dispose()
    }
}

# Thread t emits vertex t and primitive t. No title inputs or shader assets.
$source = @'
// The proxy uses a CBuffer in its fallback VS and advertises raw buffers
// in its corner VS. Give both paths live, valid bindings in the source.
cbuffer Transform : register(b0) { uint x_bias; };
ByteAddressBuffer bias : register(t0);
struct Vertex { float4 position : SV_Position; };
[outputtopology("triangle")]
[numthreads(32, 1, 1)]
void main(uint3 tid : SV_GroupThreadID, uint3 gid : SV_GroupID,
          out vertices Vertex v[32], out indices uint3 tri[32]) {
    SetMeshOutputCounts(32, 32);
    uint t = tid.x;
    v[t].position = float4(float(t & 1) + float(gid.x + x_bias + (bias.Load(0) & 127u)), float((t >> 1) & 1), 0.0, 1.0);
    tri[t] = uint3(t, (t + 1) & 31, (t + 2) & 31);
}
'@
[IO.File]::WriteAllText((Join-Path $stage 'synthetic.ms.hlsl'), $source, [Text.Encoding]::ASCII)
Check-Hash $env:DXC '073A5D88B2643622905677EF463D1CA3D4DCC7AE4A8295431D36377A57E599D8'
# The pinned converter validates at most DXIL validator 1.8. The SDK defaults
# to 1.9; request the older metadata explicitly without disabling validation.
[void](Invoke-Fixture $env:DXC '-T ms_6_6 -E main -O3 -validator-version 1.8 -Fc synthetic.ms.ll -Fo synthetic.ms.dxil synthetic.ms.hlsl' 20)
$ir = [IO.File]::ReadAllText((Join-Path $stage 'synthetic.ms.ll'))
$val = [regex]::Match($ir, '(?m)^!dx\.valver = !\{!(\d+)\}\r?$')
if (!$val.Success -or $ir -notmatch ('(?m)^!' + $val.Groups[1].Value + ' = !\{i32 1, i32 8\}\r?$')) {
    throw 'The synthetic shader must carry !dx.valver 1.8.'
}
Write-Host "Synthetic MS: $((Get-FileHash -LiteralPath (Join-Path $stage 'synthetic.ms.dxil')).Hash)"

Stage-File $test.FullName $test.Name $TestSha256
Stage-File "$root\third-party\agility\D3D12Core.dll" 'D3D12\D3D12Core.dll' '70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0'
$proxy = Join-Path $root 'third-party\meshemu'
Stage-File "$proxy\d3d12.dll" 'd3d12.dll' '51C8824D415F1932FAB3F54CD512F2EFAFEFA5F6F9FBCE9E2772C84814307624'
# Support both converter locations used by the pinned proxy and release layout.
foreach ($tools in 'tools', 'meshemu\tools') {
    Stage-File "$proxy\meshemu\tools\meshemu-conv.exe" "$tools\meshemu-conv.exe" 'FEFB2DC4926B7420054DEB0CE0FF181DE7000D760DACB6026BC2A6273A3AAB8D'
    Stage-File "$proxy\meshemu\tools\dxcompiler.dll" "$tools\dxcompiler.dll" 'F79943B02F73B621421B58A569FD6EE120D0023FB6BFA23844ECAD6B00D6A295'
}
[IO.File]::WriteAllText((Join-Path $stage 'meshemu\corner.txt'), 'on')
[IO.File]::WriteAllText((Join-Path $stage 'meshemu\sync-build.txt'), 'on')
$case = 'draw::corner_test::mesh_proxy_counted_draw_preserves_counts'
$output = Invoke-Fixture (Join-Path $stage $test.Name) "--ignored --exact $case --nocapture --test-threads=1" 60
if (!$output.Contains('test result: ok. 1 passed; 0 failed') -or !$output.Contains($case)) {
    throw 'The expected proxy test did not run.'
}
