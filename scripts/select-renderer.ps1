<#
.SYNOPSIS
Choose a staged portable renderer. No DLL swapping or installation changes.
.DESCRIPTION
MeshEmu is the default. NoMesh is experimental and needs its own pinned
core build and staging manifest. Its default action is inspection, not launch.
Only -Renderer NoMesh -Start -GameExe <absolute path> runs that core.
Use an installation outside the source tree.
-DryRun validates without writing. -PrepareOnly creates a missing portable
configuration but does not open the launcher. Neither option starts a process.
#>
[CmdletBinding(DefaultParameterSetName = 'Launch')]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [ValidateSet('MeshEmu', 'NoMesh')][string]$Renderer = 'MeshEmu',
    [switch]$Interactive,
    [Parameter(ParameterSetName = 'Inspect')][switch]$DryRun,
    [Parameter(ParameterSetName = 'Prepare')][switch]$PrepareOnly,
    [Parameter(ParameterSetName = 'Core')][switch]$Start,
    [string]$GameExe
)
Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

if ($Interactive) {
    if ($PSBoundParameters.ContainsKey('Renderer')) { throw 'Specify -Interactive or -Renderer, not both.' }
    switch ((Read-Host 'Renderer: [1] MeshEmu (default), [2] NoMesh (experimental)').Trim()) {
        ''  { $Renderer = 'MeshEmu' }
        '1' { $Renderer = 'MeshEmu' }
        '2' { $Renderer = 'NoMesh' }
        default { throw 'Choose 1 or 2. No launcher started.' }
    }
}
$experimental = $Renderer -eq 'NoMesh'
$Renderer = if ($experimental) { 'NoMesh' } else { 'MeshEmu' }

if ($Start -and (-not $experimental -or $Interactive -or -not $GameExe)) {
    throw 'Only -Renderer NoMesh -Start -GameExe <absolute path> can start the experimental core.'
}
if ($GameExe -and (-not $experimental -or (-not $Start -and -not $DryRun))) {
    throw 'Supply -GameExe only with NoMesh and -Start or -DryRun.'
}

# Each component is checked separately: a junction must not redirect a
# renderer, an executable or a writable cache into the other installation.
function Assert-Item([string]$Path, [bool]$Directory) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "$Renderer missing: $Path" }
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSProvider.Name -ne 'FileSystem' -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "$Renderer requires a local file or directory, not a link: $Path"
    }
    if ($item.PSIsContainer -ne $Directory) { throw "$Renderer unexpected file type: $Path" }
    if (-not $Directory -and $item.Length -eq 0) { throw "$Renderer empty file: $Path" }
    $item.FullName
}

function Read-Object([string]$Path, [string]$Label) {
    try {
        $utf8 = [Text.UTF8Encoding]::new($false, $true)
        if ($Label -eq 'launcher config') {
            # serde_json::from_slice does not strip a UTF-8 BOM.
            $raw = $utf8.GetString([IO.File]::ReadAllBytes($Path))
        } else {
            $raw = [IO.File]::ReadAllText($Path, $utf8)
        }
        if (-not $raw.TrimStart().StartsWith('{')) { throw 'Expected a JSON object.' }
        $raw | ConvertFrom-Json -ErrorAction Stop
    } catch { throw "Invalid $Label at $Path : $_" }
}

function Get-Field($Object, [string]$Key, [string]$Label) {
    # Rust's serde field names are case-sensitive; PowerShell lookups are not.
    if ($Object -isnot [pscustomobject] -or $null -eq $Object.PSObject.Properties[$Key] -or
        $Object.PSObject.Properties[$Key].Name -cne $Key) {
        throw "Invalid $Label : missing '$Key'."
    }
    return ,$Object.PSObject.Properties[$Key].Value
}

# Windows PowerShell 5.1 can misresolve relative literal paths from a
# location containing brackets. Anchor plain relative paths to the shell's
# filesystem location, not the process directory. Do not resolve links.
if ($Root -match '\S' -and $Root -notmatch ':|^~(?:[\\/]|$)' -and -not [IO.Path]::IsPathRooted($Root)) {
    $here = Get-Location
    if ($here.Provider.Name -ne 'FileSystem' -or $here.ProviderPath -notmatch '\A[A-Za-z]:[\\/]') {
        throw 'A relative -Root requires a local filesystem location.'
    }
    $Root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Root)
}
$rootDir = Assert-Item $Root $true
$renderers = Assert-Item (Join-Path $rootDir 'renderers') $true
$runtime = Assert-Item (Join-Path $renderers ($Renderer.ToLowerInvariant())) $true
for ($dir = [IO.DirectoryInfo]::new($runtime); $null -ne $dir; $dir = $dir.Parent) {
    if ([IO.File]::Exists((Join-Path $dir.FullName '.larp-root'))) {
        throw 'Use -Root with a staged installation outside the source tree. The launcher rejects caches and data inside it.'
    }
}

# Only slash-separated paths relative to this runtime are valid in the
# staging manifest. Never follow a rooted path, an alternate stream or '..'.
function Get-RuntimeFile([string]$Name) {
    $parts = $Name.Split('/')
    $path = $runtime
    for ($i = 0; $i -lt $parts.Length; $i++) {
        $part = $parts[$i]
        if (-not $part -or $part -match '[\x00-\x1f<>:"\\|?*]|[. ]$|^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(\.|$)') {
            throw "Invalid manifest path: $Name"
        }
        $path = Assert-Item (Join-Path $path $part) ($i -lt $parts.Length - 1)
    }
    $path
}

function Assert-Manifest {
    $manifestPath = Get-RuntimeFile 'nomesh-manifest.json'
    $manifest = Read-Object $manifestPath 'NoMesh manifest'
    $schema = Get-Field $manifest 'schema' 'manifest'
    if (($schema -isnot [int] -and $schema -isnot [long]) -or $schema -ne 1) {
        throw 'Unsupported NoMesh manifest schema.'
    }
    # This is an integrity check for a trusted local stage, not a signature.
    $pins = @{
        renderer      = 'NoMesh'
        repository    = 'https://github.com/cgz12345/larp-nomesh-patch'
        revision      = '2a724bba509957cdc76980daaeb6b5ef175f8706'
        baseRevision  = '8c65543e1b02bdb7c3c84e28a6f285f5685c7121'
        vodkaRevision = 'ad61e45734ef790fe2de3f16e425eb566e48fc2d'
    }
    foreach ($key in $pins.Keys) {
        $value = Get-Field $manifest $key 'manifest'
        if ($value -isnot [string] -or $value -cne $pins[$key]) { throw "NoMesh manifest $key mismatch." }
    }
    $tree = Get-Field $manifest 'replayTree' 'manifest'
    $build = Get-Field $manifest 'buildId' 'manifest'
    if ($tree -isnot [string] -or $tree -cne '42ed93a2b931f5e41ec46aef68fb39baa9b0512d' -or
        $build -isnot [string] -or $build -cnotmatch '\A2a724bba5099-[0-9]{14}\z') {
        throw 'Invalid NoMesh manifest replayTree or buildId.'
    }
    $files = Get-Field $manifest 'files' 'manifest'
    if ($files -isnot [pscustomobject]) { throw 'NoMesh manifest files must be a hash map.' }
    $covered = @{}
    foreach ($entry in $files.PSObject.Properties) {
        $name = $entry.Name
        if ($covered.ContainsKey($name) -or $entry.Value -isnot [string] -or $entry.Value -notmatch '\A[0-9a-f]{64}\z') {
            throw "NoMesh manifest: invalid SHA-256 or duplicate path: $name"
        }
        $file = Get-RuntimeFile $name
        if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $entry.Value) {
            throw "NoMesh SHA-256 mismatch: $name"
        }
        $covered[$name] = $true
    }
    foreach ($name in 'vodka.exe', 'D3D12/D3D12Core.dll') {
        if (-not $covered.ContainsKey($name)) { throw "NoMesh manifest missing $name." }
    }
    # Reject extra executable code beside the core and extra shader inputs.
    # Do not traverse or hash user data, logs and caches.
    foreach ($child in Get-ChildItem -LiteralPath $runtime -Force) {
        if ($child.Extension -in '.dll', '.exe' -and -not $covered.ContainsKey($child.Name)) {
            throw "NoMesh manifest does not cover: $($child.Name)"
        }
    }
    $pending = [Collections.Generic.Stack[string]]::new()
    $pending.Push('D3D12')
    $pending.Push('shader-replace')
    while ($pending.Count) {
        $prefix = $pending.Pop()
        foreach ($child in Get-ChildItem -LiteralPath (Join-Path $runtime $prefix) -Force) {
            $name = $prefix + '/' + $child.Name
            if ($child.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "NoMesh manifest: link at $name" }
            if ($child.PSIsContainer) { $pending.Push($name) }
            elseif (-not $covered.ContainsKey($name)) { throw "NoMesh manifest does not cover: $name" }
        }
    }
    $binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
    $ids = @([regex]::Matches($binary, 'VODKA-BUILD-ID:([A-Za-z0-9_.-]+);') |
        ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
    if ($ids.Count -eq 0) { throw 'NoMesh vodka.exe has no recognized build ID.' }
    if ($ids.Count -gt 1) { throw 'NoMesh vodka.exe has conflicting build IDs.' }
    if ($ids[0] -cne $build) { throw 'NoMesh manifest buildId does not match vodka.exe.' }
    $build
}

$exe = Get-RuntimeFile 'vodka.exe'
$null = Get-RuntimeFile 'D3D12/D3D12Core.dll'
$shaders = Assert-Item (Join-Path $runtime 'shader-replace') $true
$shader = Get-ChildItem -LiteralPath $shaders -File -Filter '*.dxil' -Force | Select-Object -First 1
if ($null -eq $shader) { throw "$Renderer missing shader-replace/*.dxil" }
$null = Assert-Item $shader.FullName $false
$cache = Join-Path $runtime 'cache'
$data = Join-Path $runtime 'data'
# Both cores use cache_subdir("shaders"). Check the parent before this
# fixed child: even an ordinary cache directory can contain a junction.
$writableRoots = @($cache, $data, (Join-Path $cache 'shaders'))
# The single-title MeshEmu launcher also checks this fixed directory
# (launcher/src-tauri/src/config.rs::data_dir). Never enumerate its contents.
if (-not $experimental) { $writableRoots += (Join-Path $data '7952987A') }
foreach ($path in $writableRoots) {
    if (Test-Path -LiteralPath $path) {
        $null = Assert-Item $path $true
        # A writable root can itself be a source tree below the checked runtime.
        if ([IO.File]::Exists((Join-Path $path '.larp-root'))) {
            throw "$Renderer cannot use a source tree for cache or data: $path"
        }
    }
}

$launcher = $null
$config = $null
$configExists = $false
$buildId = $null
if ($experimental) {
    foreach ($mixed in 'd3d12.dll', 'meshemu', 'tools/meshemu-conv.exe', 'vodka-launcher.exe', 'larp-launcher.exe', 'launcher-config.json') {
        if (Test-Path -LiteralPath (Join-Path $runtime $mixed)) {
            throw "NoMesh cannot use a MeshEmu proxy or an unrelated launcher: $mixed"
        }
    }
    $buildId = Assert-Manifest
    if ($GameExe) {
        if ($GameExe -notmatch '\A[A-Za-z]:[\\/]' -or [IO.Path]::GetExtension($GameExe) -ine '.exe') {
            throw 'GameExe must be an absolute local path to an .exe file.'
        }
        $GameExe = Assert-Item $GameExe $false
    }
} else {
    if (Test-Path -LiteralPath (Join-Path $runtime 'nomesh-manifest.json')) {
        throw 'NoMesh manifest found in MeshEmu. Stage the two renderers separately.'
    }
    $launcher = Get-RuntimeFile 'vodka-launcher.exe'
    foreach ($file in 'd3d12.dll', 'tools/meshemu-conv.exe', 'tools/dxcompiler.dll') {
        $null = Get-RuntimeFile $file
    }

    # The GUI selects portable mode only when the JSON already exists beside
    # it. A global or stale configuration can point back at the other core.
    $config = Join-Path $runtime 'launcher-config.json'
    $paths = [ordered]@{ larpExe = $exe; cacheDir = $cache; dataDir = $data; shaderReplace = $shaders }
    $configExists = Test-Path -LiteralPath $config
    if ($configExists) {
        $null = Assert-Item $config $false
        $saved = Get-Field (Read-Object $config 'launcher config') 'paths' 'launcher config'
        foreach ($key in $paths.Keys) {
            $value = Get-Field $saved $key 'launcher config'
            if ($value -isnot [string] -or -not $paths[$key].Equals($value.Replace('/', '\'), [StringComparison]::OrdinalIgnoreCase)) {
                throw "Portable config mismatch: paths.$key. Check $config; nothing was overwritten."
            }
        }
    } elseif (-not $DryRun) {
        $json = @{ paths = $paths } | ConvertTo-Json -Depth 3
        $bytes = [Text.UTF8Encoding]::new($false).GetBytes($json)
        # Stage beside the profile in the trusted local runtime. Only a
        # successful CreateNew gives us a file to clean up on failure.
        $part = Join-Path $runtime ([IO.Path]::GetRandomFileName() + '.part')
        $stream = [IO.File]::Open($part, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try {
            try {
                $stream.Write($bytes, 0, $bytes.Length)
                $stream.Flush($true)
            } finally { $stream.Dispose() }
            # The two-argument Move never replaces a concurrent winner.
            [IO.File]::Move($part, $config)
        } catch {
            [IO.File]::Delete($part)
            throw
        }
        $configExists = $true
    }
}

if ($DryRun -or $PrepareOnly -or ($experimental -and -not $Start)) {
    [pscustomobject]@{
        Renderer = $Renderer; Experimental = $experimental; RuntimeDir = $runtime
        Launcher = $launcher; Executable = $exe; BuildId = $buildId
        CacheDir = $cache; DataDir = $data; ShaderReplace = $shaders
        ConfigPath = $config; ConfigExists = $configExists
    }
    return
}

# No shell, DLL copying or environment changes
# in the calling session. The Windows file name cannot contain a quote.
$info = [Diagnostics.ProcessStartInfo]::new()
$info.UseShellExecute = $false
$info.WorkingDirectory = $runtime
$info.EnvironmentVariables['LARP_CACHE_DIR'] = $cache
$info.EnvironmentVariables['LARP_DATA_DIR'] = $data
$info.EnvironmentVariables['LARP_SHADER_REPLACE'] = $shaders
if ($experimental) {
    $info.FileName = $exe
    $info.Arguments = 'run "' + $GameExe + '" --execute'
} else {
    $info.FileName = $launcher
}
$process = [Diagnostics.Process]::Start($info)
$process.Dispose()
