#Requires -Version 7.2
<#
.SYNOPSIS
Prepare the optional NoMesh engine from pinned, local Git objects. Windows x64 only.
.DESCRIPTION
Source: cgz12345/larp-nomesh-patch v0.8.5 (GPL-3.0-or-later) and the
skuza-oss/vodka v0.5.5 scaffold and v0.7.0 target. No release binary input.
-DryRun checks the pins without writing files or executing upstream code.
-Prepare replays the reviewed Python migration, including its temporary Git
commit and merge, under a fresh private scratch directory. -Build repeats
that replay and builds only the core with the offline, locked Cargo cache.
Use the shared exclusive helper on the integration workstation. Keep scratch
for inspection. No title, launcher, installer or SDK download is invoked.
.PARAMETER Source
Local NoMesh Git repository containing the pinned tag commit. Its working
files, including any untracked scripts or previously built programs, are ignored.
.PARAMETER Root
Existing parent for renderers/nomesh. An existing engine is never overwritten.
.PARAMETER BuildRoot
Existing local scratch parent outside the runtime and both source checkouts.
.PARAMETER FfxRoot
Local FidelityFX SDK v2.4.0 sources, commit 7539ae8b6568ad29ed78a753404351daf3b5cca7.
#>
[CmdletBinding(DefaultParameterSetName='Plan')]
param(
    [Parameter(Mandatory)][string]$Source,
    [Parameter(Mandatory)][string]$Root,
    [string]$VodkaSource = (Join-Path $PSScriptRoot '..'),
    [Parameter(ParameterSetName='Plan')][switch]$DryRun,
    [Parameter(Mandatory, ParameterSetName='Prepare')][switch]$Prepare,
    [Parameter(Mandatory, ParameterSetName='Build')][switch]$Build,
    [Parameter(Mandatory, ParameterSetName='Prepare')]
    [Parameter(Mandatory, ParameterSetName='Build')][string]$BuildRoot,
    [Parameter(Mandatory, ParameterSetName='Build')][string]$FfxRoot,
    [Parameter(ParameterSetName='Build')][string]$Dxc = $env:DXC
)
$ErrorActionPreference = 'Stop'
if (($PSCmdlet.ParameterSetName -eq 'Prepare' -and !$Prepare) -or
    ($PSCmdlet.ParameterSetName -eq 'Build' -and !$Build)) {
    throw 'Select -Prepare or -Build explicitly, or use -DryRun for inspection.'
}
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Use x64 PowerShell on Windows.' }
$repository = 'https://github.com/cgz12345/larp-nomesh-patch'
$pin = '2a724bba509957cdc76980daaeb6b5ef175f8706'
$base = '8c65543e1b02bdb7c3c84e28a6f285f5685c7121'
$target = 'ad61e45734ef790fe2de3f16e425eb566e48fc2d'
$git = (Get-Command git.exe -CommandType Application | Select-Object -First 1).Source

function Local-Directory([string]$Path) {
    $dir = Get-Item -LiteralPath $Path -Force
    if (!$dir.PSIsContainer -or $dir.FullName -notmatch '^[A-Za-z]:\\') { throw "Expected a local directory: $Path" }
    for ($p = $dir; $p; $p = $p.Parent) {
        if ($p.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Linked directory: $p" }
    }
    return $dir.FullName
}

# Settings apply only to child processes. In particular, never inherit an index,
# hooks, object replacement, remote helper, or a shared shader / target override.
$settings = @{
    GIT_ALLOW_PROTOCOL='file'; GIT_NO_LAZY_FETCH='1'; GIT_TERMINAL_PROMPT='0'
    GIT_NO_REPLACE_OBJECTS='1'; GIT_CONFIG_GLOBAL='NUL'; GIT_CONFIG_NOSYSTEM='1'
    GIT_CONFIG_COUNT='3'; GIT_CONFIG_KEY_0='core.autocrlf'; GIT_CONFIG_VALUE_0='false'
    GIT_CONFIG_KEY_1='core.longpaths'; GIT_CONFIG_VALUE_1='true'
    GIT_CONFIG_KEY_2='core.fsmonitor'; GIT_CONFIG_VALUE_2='false'
    PYTHONDONTWRITEBYTECODE='1'; PYTHONNOUSERSITE='1'; PYTHONUTF8='1'
}
function Invoke-Tool([string]$Exe, [string]$At, [string[]]$Arguments, [switch]$Capture) {
    $info = [Diagnostics.ProcessStartInfo]::new($Exe)
    $info.WorkingDirectory = $At
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $Capture.IsPresent
    foreach ($arg in $Arguments) { $info.ArgumentList.Add($arg) }
    foreach ($key in @($info.Environment.Keys)) {
        if ($key -match '^(GIT_|PYTHON|LARP_|MESHEMU_|VODKA_|PASCALVODKA_|CARGO_(?!HOME$)|RUSTC|RUSTFLAGS)') {
            [void]$info.Environment.Remove($key)
        }
    }
    foreach ($key in $settings.Keys) { $info.Environment[$key] = $settings[$key] }
    $child = [Diagnostics.Process]::Start($info)
    try {
        if ($Capture) { $value = $child.StandardOutput.ReadToEnd().Trim() }
        $child.WaitForExit()
        if ($child.ExitCode) { throw "$Exe $($Arguments[0]) failed ($($child.ExitCode))." }
        if ($Capture) { return $value }
    } finally { $child.Dispose() }
}

function Assert-Tree([string]$Repo, [string]$Commit, [string]$Tree) {
    $actual = Invoke-Tool $git $Repo @('rev-parse','--verify',"$Commit^{tree}") -Capture
    if ($actual -cne $Tree) { throw "Unexpected source tree at $Commit." }
}
$Source = Local-Directory $Source
$VodkaSource = Local-Directory $VodkaSource
$Root = Local-Directory $Root
foreach ($dir in $Source, $VodkaSource) {
    if (("$Root\").StartsWith("$dir\", [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Keep the runtime outside both source repositories.'
    }
}
for ($dir = [IO.DirectoryInfo]::new($Root); $dir; $dir = $dir.Parent) {
    if ([IO.File]::Exists((Join-Path $dir.FullName '.larp-root'))) {
        throw 'Use an output parent outside the source tree.'
    }
}
$renderers = Join-Path $Root 'renderers'
if (Test-Path -LiteralPath $renderers) { $renderers = Local-Directory $renderers }
$engine = Join-Path $renderers 'nomesh'
if (Test-Path -LiteralPath $engine) { throw "Refusing to replace $engine" }
Assert-Tree $Source $pin '7182e6eb56b142227d326666b25a821427eb07f1'
Assert-Tree $VodkaSource $base 'b3040422f4078b34b7243d874deed6e24ed925ca'
Assert-Tree $VodkaSource $target '425722b981868e58a52d77be28f2330a6cc6e01e'
if ((Invoke-Tool $git $VodkaSource @('merge-base',$base,$target) -Capture) -cne $base) {
    throw 'The local Vodka repository needs the complete history between the two pinned commits.'
}
Write-Host "NoMesh $pin on Vodka $target via $base -> $engine"
if ($PSCmdlet.ParameterSetName -eq 'Plan') { return }

$BuildRoot = Local-Directory $BuildRoot
foreach ($path in $Root, $Source, $VodkaSource) {
    if (("$BuildRoot\").StartsWith("$path\", [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Keep the build folder outside the runtime and source repositories.'
    }
}
$python = (Get-Command python.exe -CommandType Application | Select-Object -First 1).Source
if ($Build) {
    $FfxRoot = Local-Directory $FfxRoot
    if (!$Dxc -or !(Test-Path -LiteralPath $Dxc -PathType Leaf)) { throw 'Specify a trusted local x64 dxc.exe.' }
    $Dxc = (Get-Item -LiteralPath $Dxc).FullName
    $cargo = (Get-Command cargo.exe -CommandType Application | Select-Object -First 1).Source
}
$work = Join-Path $BuildRoot ('nomesh-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $work)
Write-Host "Private build directory: $work"
$settings.TEMP = $settings.TMP = $settings.TMPDIR = $work
$settings.GIT_CEILING_DIRECTORIES = $work
$settings.GIT_TEMPLATE_DIR = (New-Item -ItemType Directory -Path (Join-Path $work 'empty-template')).FullName

# Git alternates expose local objects for reading only. New refs, indexes,
# temporary merge commits and patch writes belong to the scratch copies.
function New-Input([string]$LocalRepo, [string]$Name, [string]$Commit) {
    $path = Join-Path $work $Name
    $objects = Invoke-Tool $git $LocalRepo @('rev-parse','--path-format=absolute','--git-path','objects') -Capture
    $objects = (Local-Directory $objects).Replace('\','/')
    Invoke-Tool $git $work @('init','--quiet',$path)
    [void][IO.Directory]::CreateDirectory((Join-Path $path '.git\objects\info'))
    [IO.File]::WriteAllText((Join-Path $path '.git\objects\info\alternates'), $objects + [char]10)
    Invoke-Tool $git $path @('checkout','--quiet','--detach',$Commit)
    return $path
}
$patch = New-Input $Source 'patch' $pin
$scaffold = New-Input $VodkaSource 'base' $base
Invoke-Tool $git $scaffold @('update-ref','refs/heads/vodka070',$target)
$integration = Join-Path $work 'integration'
$ledger = Join-Path $work 'full070.json'
Invoke-Tool $python $patch @('-B','-s','-S','tools/prepare-vodka070-full.py','--vodka',$scaffold,'--out',$integration,'--ledger',$ledger)
$report = Get-Content -LiteralPath $ledger -Raw | ConvertFrom-Json
if ($report.vodka_commit -cne $target -or $report.replay_scaffold_commit -cne $base -or
    $report.resolved_conflict_files -ne 71 -or $report.production_ready -isnot [bool] -or
    $report.production_ready -or $report.source_tree -cne '42ed93a2b931f5e41ec46aef68fb39baa9b0512d') {
    throw 'Unexpected NoMesh replay ledger.'
}
Write-Host "Prepared $integration from source tree $($report.source_tree); upstream marks this experimental."
if ($Prepare) { return }

# Stage only the exact FFX headers and shader sources pinned by the integration.
# Its build.rs also verifies their BLAKE3 hashes before applying local fixes.
$ffx = Join-Path $work 'ffx'
$gpuBuild = Get-Content -LiteralPath (Join-Path $integration 'crates\larp-gpu\build.rs') -Raw
$inputs = [regex]::Matches($gpuBuild,'// sha256: ([0-9a-f]{64})\s*\(\s*"(Kits/FidelityFX/[a-zA-Z0-9_/-]+\.(?:h|hlsl))"')
if ($inputs.Count -ne 13) { throw 'Unexpected FidelityFX SDK input list.' }
foreach ($inputFile in $inputs) {
    $relative = $inputFile.Groups[2].Value
    $dest = Join-Path $ffx $relative
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest))
    [IO.File]::Copy((Join-Path $FfxRoot $relative), $dest, $false)
    if ((Get-FileHash -LiteralPath $dest).Hash -ne $inputFile.Groups[1].Value) { throw "FidelityFX mismatch: $relative" }
}

$buildId = $pin.Substring(0,12) + '-' + [DateTime]::UtcNow.ToString('yyyyMMddHHmmss')
$triple = 'x86_64-pc-windows-msvc'
$settings.CARGO_TARGET_DIR = Join-Path $work 'cargo-target'
$settings.CARGO_BUILD_JOBS = '1'
$settings.CARGO_PROFILE_RELEASE_LTO = 'false'
$settings.CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '12'
$settings.CARGO_PROFILE_RELEASE_DEBUG = '0'
$settings.CARGO_NET_OFFLINE = 'true'
$settings.RUSTUP_TOOLCHAIN = "1.98.1-$triple"
$settings.LARP_FFX_DIR = $ffx
$settings.DXC = $Dxc
$settings.VODKA_BUILD_ID = $buildId
Invoke-Tool $cargo $integration @('build','--offline','--locked','--release','--target',$triple,'-p','larp','--bin','vodka')
$exe = Join-Path $settings.CARGO_TARGET_DIR "$triple\release\vodka.exe"
# Match the selector before staging: identical stamps are fine, conflicting IDs are not.
$binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
$ids = @([regex]::Matches($binary, 'VODKA-BUILD-ID:([A-Za-z0-9_.-]+);') |
    ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
$binary = $null
if ($ids.Count -gt 1) { throw 'NoMesh vodka.exe has conflicting build IDs.' }
if ($ids.Count -eq 0 -or $ids[0] -cne $buildId) {
    throw 'The core does not carry the fresh NoMesh build ID.'
}

# No installer, launcher, MeshEmu proxy, cache or existing DXIL directory.
# Publish only after all assets were verified in the new sibling directory.
$stage = Join-Path $renderers ('.nomesh-' + [guid]::NewGuid().ToString('N') + '.part')
[void](New-Item -ItemType Directory -Path $stage)
$files = [ordered]@{}
function Copy-Asset([string]$From, [string]$Relative, [string]$PinHash) {
    $item = Get-Item -LiteralPath $From -Force
    if (!$item.Length -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a non-empty local file: $From"
    }
    $path = Join-Path $stage $Relative
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::Copy($item.FullName, $path, $false)
    $hash = (Get-FileHash -LiteralPath $path).Hash
    if ($PinHash -and $hash -ne $PinHash) { throw "Digest mismatch: $Relative" }
    $files[$Relative] = $hash
}
Copy-Asset $exe 'vodka.exe'
Copy-Asset "$PSScriptRoot\..\third-party\agility\D3D12Core.dll" 'D3D12/D3D12Core.dll' '70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0'
Copy-Asset "$integration\LICENSE" 'LICENSE'
Copy-Asset "$patch\THIRD-PARTY-NOTICES.md" 'THIRD-PARTY-NOTICES.md'
Copy-Asset "$integration\crates\larp-gpu\d3d12ma\LICENSE.txt" 'licenses/D3D12MA-LICENSE.txt'
Copy-Asset "$integration\crates\larp-gpu\d3d12ma\NOTICES.txt" 'licenses/D3D12MA-NOTICES.txt'
Copy-Asset "$integration\crates\larp-ultrawide\CREDITS.txt" 'licenses/VI-Ultrawide-CREDITS.txt'
$shaders = Local-Directory (Join-Path $integration 'target\shader-replace')
$metadataCount = 0
foreach ($dir in '', 'heap-2097152', 'no-ray', 'no-ray/heap-2097152', 'nvidia-od', 'nvidia-od/heap-2097152') {
    $from = Local-Directory (Join-Path $shaders $dir)
    $prefix = if ($dir) { "$dir/" } else { '' }
    $count = 0
    foreach ($asset in Get-ChildItem -LiteralPath $from -File) {
        if ($asset.Name -cnotmatch '^[0-9a-f]{16}\.(compute|pixel|vertex|mesh)\.(dxil|interface|views)$') { continue }
        Copy-Asset $asset.FullName "shader-replace/$prefix$($asset.Name)"
        if ($asset.Extension -eq '.dxil') { $count++ } else { $metadataCount++ }
    }
    $expected = if ($dir -like 'no-ray*') { 8 } elseif ($dir -like 'nvidia-od*') { 1 } else { 94 }
    if ($count -ne $expected) { throw "Unexpected shader count $count (expected $expected) in $from" }
}
if ($metadataCount -ne 69) { throw "Unexpected shader metadata count $metadataCount (expected 69)." }
$manifest = [ordered]@{
    schema = 1; renderer = 'NoMesh'; repository = $repository; revision = $pin
    baseRevision = $base; vodkaRevision = $target; replayTree = $report.source_tree
    buildId = $buildId; files = $files
}
$manifest | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $stage 'nomesh-manifest.json') -Encoding utf8NoBOM
[IO.Directory]::Move($stage, $engine)
Write-Host "Staged experimental NoMesh core $buildId at $engine. No runtime was started."
