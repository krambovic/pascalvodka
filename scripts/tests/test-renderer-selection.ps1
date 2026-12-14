# Windows PowerShell 5.1 or pwsh. Test only offline modes against text placeholders.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$fixture = Join-Path $temp ('vodka render [A&B] ' + [char]0x0416 + [guid]::NewGuid().ToString('N'))
$root = Join-Path $fixture 'stable release'
$selector = Join-Path $root 'scripts\select-renderer.ps1'
$mesh = Join-Path $root 'renderers\meshemu'
$nomesh = Join-Path $root 'renderers\nomesh'
$oldEnv = @{}
$cases = 0

# A regression must not launch even a placeholder via Start-Process.
function Start-Process { throw 'Unexpected process launch in offline mode.' }

function Set-FixtureFile([string]$Dir, [string]$Name, [string]$Content) {
    $file = Join-Path $Dir $Name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($file))
    [IO.File]::WriteAllText($file, $Content)
}

# Include empty directories and content, not just filenames. The only permitted
# addition is the selected portable config on its first -PrepareOnly.
function Get-Tree([string]$Except) {
    $entries = Get-ChildItem -LiteralPath $fixture -Recurse -Force | Sort-Object FullName | ForEach-Object {
        if ($_.FullName -ne $Except) {
            if ($_.PSIsContainer) { "$($_.FullName)\" }
            else {
                $digest = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash
                "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $digest"
            }
        }
    }
    return $entries -join [Environment]::NewLine
}

function Invoke-Selection([hashtable]$Options, [string]$Reject, [switch]$Prepare, [string]$NewFile) {
    $before = Get-Tree
    $failure = $null
    try {
        if ($Prepare) { $result = & $selector @Options -PrepareOnly }
        else { $result = & $selector @Options -DryRun }
    } catch { $failure = $_ }
    if ($before -cne (Get-Tree $NewFile)) { throw 'Unexpected change to the portable tree.' }
    if ($Reject) {
        if (!$failure) { throw "Expected selection to fail: $Reject" }
        $cause = $failure.Exception.GetBaseException().GetType().Name
        if ("$($failure.FullyQualifiedErrorId) $cause $failure" -notmatch $Reject) { throw $failure }
    } elseif ($failure) { throw $failure }
    $script:cases++
    if (!$Reject) { return $result }
}

# Inject only in the launch-disabled fixture. Never put fault switches in the selector.
function Set-PrepareFault([string]$Site, [string]$Replacement) {
    $at = $offline.IndexOf($Site, [StringComparison]::Ordinal)
    if ($at -lt 0 -or $at -ne $offline.LastIndexOf($Site, [StringComparison]::Ordinal)) {
        throw "Review the first-config fault site: $Site"
    }
    [IO.File]::WriteAllText($selector, $offline.Replace($Site, $Replacement))
}

function Assert-Plan([hashtable]$Options, [string]$Name, [string]$Dir, [switch]$Configured, [switch]$Prepare) {
    $plan = Invoke-Selection $Options -Prepare:$Prepare
    $expected = @{
        Renderer = $Name
        Experimental = ($Name -eq 'NoMesh')
        RuntimeDir = $Dir
        Launcher = Join-Path $Dir 'vodka-launcher.exe'
        Executable = Join-Path $Dir 'vodka.exe'
        CacheDir = Join-Path $Dir 'cache'
        DataDir = Join-Path $Dir 'data'
        ShaderReplace = Join-Path $Dir 'shader-replace'
        ConfigPath = Join-Path $Dir 'launcher-config.json'
        ConfigExists = $Configured.IsPresent
    }
    if ($Name -eq 'NoMesh') {
        $expected.Launcher = $null
        $expected.ConfigPath = $null
    }
    if (@($plan).Count -ne 1) { throw 'Expected a single renderer selection.' }
    foreach ($key in $expected.Keys) {
        if ($plan.PSObject.Properties.Name -notcontains $key -or $plan.$key -ne $expected[$key]) {
            throw "$Name $key expected '$($expected[$key])', got '$($plan.$key)'."
        }
    }
    return $plan
}

function Assert-PortableConfig([hashtable]$Options, $Plan) {
    [void](Invoke-Selection $Options -Prepare -NewFile $Plan.ConfigPath)
    # Read as bytes: a BOM accepted by ReadAllText is not valid for serde_json.
    $json = [Text.UTF8Encoding]::new($false, $true).GetString([IO.File]::ReadAllBytes($Plan.ConfigPath))
    if (!$json.TrimStart().StartsWith('{')) { throw 'Expected a UTF-8 object without a BOM.' }
    $config = $json | ConvertFrom-Json
    # serde uses the exact camelCase keys, unlike PowerShell's property lookup.
    if ($config.PSObject.Properties.Name -cnotcontains 'paths') { throw 'Missing paths.' }
    $paths = $config.paths
    foreach ($key in 'larpExe', 'cacheDir', 'dataDir', 'shaderReplace') {
        if ($paths.PSObject.Properties.Name -cnotcontains $key) { throw "Missing $key." }
    }
    if ($paths.larpExe -ne $Plan.Executable -or $paths.cacheDir -ne $Plan.CacheDir -or
        $paths.dataDir -ne $Plan.DataDir -or $paths.shaderReplace -ne $Plan.ShaderReplace) {
        throw "Wrong portable paths in $($Plan.ConfigPath)."
    }
    # Keep unrelated user preferences and reject cross-renderer paths without rewriting anything.
    $config | Add-Member -NotePropertyName language -NotePropertyValue 'ru' -Force
    [IO.File]::WriteAllText($Plan.ConfigPath, ($config | ConvertTo-Json -Depth 10))
    [void](Invoke-Selection $Options -Prepare)
    [void](Assert-Plan $Options $Plan.Renderer $Plan.RuntimeDir -Configured)
}

try {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $selector))
    # Start-Process cannot intercept the selector's direct .NET launch.
    # Replace only that call in the temporary copy; fail closed if it changes.
    $source = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\select-renderer.ps1'))
    $launch = '$process = [Diagnostics.Process]::Start($info)'
    if (!$source.Contains($launch)) { throw 'Review the offline process guard before running these tests.' }
    $offline = $source.Replace($launch, "throw 'Unexpected process launch in offline mode.'")
    if ($offline -match '::\s*Start\s*\(') { throw 'Uncovered process start in selector fixture.' }
    [IO.File]::WriteAllText($selector, $offline)
    foreach ($key in 'LARP_CACHE_DIR', 'LARP_DATA_DIR', 'LARP_SHADER_REPLACE') {
        $oldEnv[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, (Join-Path $root "foreign\$key"))
    }
    $chooseMesh = @{ Root = $root; Renderer = 'MeshEmu' }
    $chooseNoMesh = @{ Root = $root; Renderer = 'NoMesh' }
    $common = 'vodka.exe', 'D3D12/D3D12Core.dll', 'shader-replace/a.dxil'
    foreach ($file in $common + @('vodka-launcher.exe', 'd3d12.dll', 'tools/dxcompiler.dll')) {
        Set-FixtureFile $mesh $file "MeshEmu $file"
    }
    Invoke-Selection @{} 'meshemu-conv'
    Set-FixtureFile $mesh 'tools/meshemu-conv.exe' 'converter'
    $default = Assert-Plan @{} 'MeshEmu' $mesh
    Invoke-Selection $chooseNoMesh 'nomesh'
    Invoke-Selection @{ Renderer = 'unknown' } 'ValidateSet|ParameterArgumentValidation'

    $manifest = [ordered]@{
        schema = 1
        renderer = 'NoMesh'
        repository = 'https://github.com/cgz12345/larp-nomesh-patch'
        revision = '2a724bba509957cdc76980daaeb6b5ef175f8706'
        baseRevision = '8c65543e1b02bdb7c3c84e28a6f285f5685c7121'
        vodkaRevision = 'ad61e45734ef790fe2de3f16e425eb566e48fc2d'
        replayTree = '42ed93a2b931f5e41ec46aef68fb39baa9b0512d'
        buildId = '2a724bba5099-20261214010000'
        files = [ordered]@{}
    }
    $contents = @{}
    foreach ($file in $common) {
        $contents[$file] = if ($file -eq 'vodka.exe') { "VODKA-BUILD-ID:$($manifest.buildId);" } else { "NoMesh $file" }
        Set-FixtureFile $nomesh $file $contents[$file]
        $manifest.files[$file] = (Get-FileHash -LiteralPath (Join-Path $nomesh $file)).Hash
    }
    Invoke-Selection $chooseNoMesh 'manifest'
    $identity = $manifest | ConvertTo-Json -Depth 4
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace($manifest.revision, ('a' * 40)))
    Invoke-Selection $chooseNoMesh 'revision'
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace($manifest.replayTree, ('b' * 40)))
    Invoke-Selection $chooseNoMesh 'replayTree'
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace($manifest.repository, 'wrong-fork'))
    Invoke-Selection $chooseNoMesh 'repository|manifest'
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace('NoMesh', 'MeshEmu'))
    Invoke-Selection $chooseNoMesh 'renderer|manifest'
    # A matching file digest does not imply the executable matches the stated build.
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace($manifest.buildId, '2a724bba5099-20261214010001'))
    Invoke-Selection $chooseNoMesh 'NoMesh manifest buildId does not match vodka\.exe\.'

    # Check a literal copy of the pre-stage guard against the same text files as the
    # offline selector. Never load or execute code from the preparation script.
    $buildGuard = {
        $binary = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
        $ids = @([regex]::Matches($binary, 'VODKA-BUILD-ID:([A-Za-z0-9_.-]+);') |
            ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
        $binary = $null
        if ($ids.Count -gt 1) { throw 'NoMesh vodka.exe has conflicting build IDs.' }
        if ($ids.Count -eq 0 -or $ids[0] -cne $buildId) {
            throw 'The core does not carry the fresh NoMesh build ID.'
        }
    }
    $prep = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\prepare-nomesh.ps1')) -replace '\r?\n[ \t]*', "`n"
    $guard = $buildGuard.ToString().Trim() -replace '\r?\n[ \t]*', "`n"
    $coreAt = $prep.IndexOf('$exe = Join-Path $settings.CARGO_TARGET_DIR', [StringComparison]::Ordinal)
    $guardAt = $prep.IndexOf($guard, [StringComparison]::Ordinal)
    $stageAt = $prep.IndexOf('$stage = Join-Path $renderers', [StringComparison]::Ordinal)
    if ($coreAt -lt 0 -or $guardAt -le $coreAt -or $stageAt -le $guardAt) {
        throw 'Review the offline NoMesh build guard before staging.'
    }

    # Keep the digest correct for each text placeholder so the stamp check runs.
    function Set-NoMeshCoreFixture([string]$Text, [string]$Expected = '') {
        Set-FixtureFile $nomesh 'vodka.exe' $Text
        $exe = Join-Path $nomesh 'vodka.exe'
        $buildId = $manifest.buildId
        $failure = ''
        try { & $buildGuard } catch { $failure = $_.Exception.Message }
        if ($failure -cne $Expected) { throw "NoMesh build guard expected '$Expected', got '$failure'." }
        $hash = (Get-FileHash -LiteralPath $exe).Hash
        Set-FixtureFile $nomesh 'nomesh-manifest.json' ($identity.Replace($manifest.files['vodka.exe'], $hash))
    }
    $stamp = $contents['vodka.exe']
    $otherStamp = 'VODKA-BUILD-ID:2a724bba5099-20261214010001;'
    $notFresh = 'The core does not carry the fresh NoMesh build ID.'
    Set-NoMeshCoreFixture 'unstamped placeholder' $notFresh
    Invoke-Selection $chooseNoMesh 'NoMesh vodka\.exe has no recognized build ID\.'
    foreach ($text in $otherStamp, $stamp.ToUpperInvariant()) {
        Set-NoMeshCoreFixture $text $notFresh
        Invoke-Selection $chooseNoMesh 'NoMesh manifest buildId does not match vodka\.exe\.'
    }
    foreach ($text in ($stamp + $otherStamp), ($otherStamp + $stamp), ($stamp + $stamp.ToUpperInvariant()),
        ($stamp + 'VODKA-BUILD-ID:old_7.v-1;')) {
        Set-NoMeshCoreFixture $text 'NoMesh vodka.exe has conflicting build IDs.'
        Invoke-Selection $chooseNoMesh 'NoMesh vodka\.exe has conflicting build IDs\.'
    }
    Set-NoMeshCoreFixture ($stamp + $stamp)
    $repeated = Assert-Plan $chooseNoMesh 'NoMesh' $nomesh
    if ($repeated.BuildId -cne $manifest.buildId) { throw 'Identical stamps changed the selected build ID.' }

    Set-NoMeshCoreFixture $stamp
    $experimental = Assert-Plan $chooseNoMesh 'NoMesh' $nomesh
    [void](Assert-Plan $chooseMesh 'MeshEmu' $mesh)

    # Do not silently substitute the available experimental backend for a broken default.
    Remove-Item -LiteralPath (Join-Path $mesh 'vodka.exe')
    Invoke-Selection @{} 'vodka\.exe'
    [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh)
    Set-FixtureFile $mesh 'vodka.exe' 'MeshEmu vodka.exe'

    Set-FixtureFile $mesh 'd3d12.dll' ''
    Invoke-Selection @{} 'MeshEmu empty file: .*d3d12\.dll'
    Invoke-Selection $chooseMesh 'MeshEmu empty file: .*d3d12\.dll' -Prepare
    [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh)
    Set-FixtureFile $mesh 'd3d12.dll' 'MeshEmu d3d12.dll'

    foreach ($file in 'd3d12.dll', 'tools/meshemu-conv.exe', 'vodka-launcher.exe', 'launcher-config.json') {
        Set-FixtureFile $nomesh $file 'wrong proxy'
        Invoke-Selection $chooseNoMesh 'proxy|meshemu|launcher'
        Remove-Item -LiteralPath (Join-Path $nomesh $file)
    }
    foreach ($file in $common) {
        Set-FixtureFile $nomesh $file ($contents[$file] + 'stale')
        Invoke-Selection $chooseNoMesh 'SHA-?256|hash'
        Set-FixtureFile $nomesh $file $contents[$file]
    }

    # Empty marker files only in this temporary tree. Check before any
    # portable config exists: even -PrepareOnly must reject without writing.
    foreach ($selection in $chooseMesh, $chooseNoMesh) {
        $isMesh = $selection.Renderer -eq 'MeshEmu'
        $dir = if ($isMesh) { $mesh } else { $nomesh }
        # The parent alone is not enough: shader translation opens this child.
        Set-FixtureFile $dir 'cache\shaders' 'not a directory'
        Invoke-Selection $selection 'unexpected file type: .*cache[\\/]shaders'
        Invoke-Selection $selection 'unexpected file type: .*cache[\\/]shaders' -Prepare
        Remove-Item -LiteralPath (Join-Path $dir 'cache\shaders')
        [void](Assert-Plan $selection $selection.Renderer $dir) # empty parent
        foreach ($leaf in 'cache', 'data', 'cache\shaders') {
            $marker = "$leaf\.larp-root"
            Set-FixtureFile $dir $marker ''
            Invoke-Selection $selection 'source tree'
            Invoke-Selection $selection 'source tree' -Prepare
            if ($isMesh) { [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh) }
            else { [void](Assert-Plan $chooseMesh 'MeshEmu' $mesh) }
            Remove-Item -LiteralPath (Join-Path $dir $marker) -Force
        }
        [void](Assert-Plan $selection $selection.Renderer $dir) # empty shader directory
    }

    # A regular file in place of the launcher's title directory must block
    # first-time preparation before any portable profile is published.
    $slot = 'data/7952987A'
    Set-FixtureFile $mesh $slot 'not a directory'
    Invoke-Selection $chooseMesh 'unexpected file type: .*7952987A'
    Invoke-Selection $chooseMesh 'unexpected file type: .*7952987A' -Prepare
    Remove-Item -LiteralPath (Join-Path $mesh $slot)

    # Switching with warm caches must not merge, relocate or clear either backend.
    Set-FixtureFile $mesh 'cache/shaders/warm' 'MeshEmu cache'
    Set-FixtureFile $nomesh 'cache/shaders/warm' 'NoMesh cache'

    # A partial first write must not leave a visible profile or a staging file.
    Set-PrepareFault '$stream.Write($bytes, 0, $bytes.Length)' '$stream.WriteByte(123); throw "Interrupted write"'
    Invoke-Selection $chooseMesh 'Interrupted write' -Prepare

    # Losing a staging-name collision must never delete the other writer's file.
    Set-FixtureFile $mesh 'occupied.part' 'other writer'
    Set-PrepareFault '[IO.Path]::GetRandomFileName()' "'occupied'"
    Invoke-Selection $chooseMesh 'IOException' -Prepare
    Remove-Item -LiteralPath (Join-Path $mesh 'occupied.part')

    # Simulate another writer winning after the initial absence check, before publication.
    $move = '[IO.File]::Move($part, $config)'
    $winner = 'if ([IO.File]::Exists($config)) { throw "Early publication" }; [IO.File]::WriteAllText($config, ''{}''); '
    Set-PrepareFault $move ($winner + $move)
    Invoke-Selection $chooseMesh 'IOException' -Prepare -NewFile $default.ConfigPath
    if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($default.ConfigPath)) -cne '{}') {
        throw 'A competing profile was overwritten.'
    }
    Remove-Item -LiteralPath $default.ConfigPath
    [IO.File]::WriteAllText($selector, $offline)
    Assert-PortableConfig $chooseMesh $default
    [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh -Prepare)
    $original = [IO.File]::ReadAllText($default.ConfigPath)
    $other = @{
        larpExe = $experimental.Executable
        cacheDir = $experimental.CacheDir
        dataDir = $experimental.DataDir
        shaderReplace = $experimental.ShaderReplace
    }
    foreach ($key in $other.Keys) {
        $config = $original | ConvertFrom-Json
        $config.paths.$key = $other[$key]
        [IO.File]::WriteAllText($default.ConfigPath, ($config | ConvertTo-Json -Depth 10))
        Invoke-Selection $chooseMesh 'config' -Prepare
    }
    [IO.File]::WriteAllText($default.ConfigPath, $original.Replace('"larpExe"', '"LarpExe"'))
    Invoke-Selection $chooseMesh 'config'
    [IO.File]::WriteAllText($default.ConfigPath, $original, [Text.UTF8Encoding]::new($true))
    Invoke-Selection $chooseMesh 'BOM|config'
    [IO.File]::WriteAllText($default.ConfigPath, '{invalid')
    Invoke-Selection $chooseMesh 'JSON|config'
    [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh)
    [IO.File]::WriteAllText($default.ConfigPath, $original)
    [void](Assert-Plan @{} 'MeshEmu' $mesh -Configured)

    # The standard release does not ship a selector. Move the offline
    # fixture script to a sibling source tree, keeping both warm roots fixed.
    $checkout = Join-Path $fixture 'source'
    Set-FixtureFile $checkout '.larp-root' ''
    [void][IO.Directory]::CreateDirectory((Join-Path $checkout 'renderers\meshemu'))
    [void][IO.Directory]::CreateDirectory((Join-Path $checkout 'scripts'))
    $fromSource = Join-Path $checkout 'scripts\select-renderer.ps1'
    [IO.File]::Move($selector, $fromSource)
    $selector = $fromSource
    Invoke-Selection @{} 'source tree'
    # Match updater::tests::standard_update_rejects_nomesh_runner_or_launcher:
    # even an empty marker disqualifies an otherwise valid standard install.
    Set-FixtureFile $mesh 'nomesh-manifest.json' ''
    Invoke-Selection $chooseMesh 'NoMesh manifest found in MeshEmu'
    Invoke-Selection $chooseMesh 'NoMesh manifest found in MeshEmu' -Prepare
    Remove-Item -LiteralPath (Join-Path $mesh 'nomesh-manifest.json')

    # All staged hashes still match after a stale driver variant is left
    # behind. Only the runtime copy should block NoMesh, not the warm cache.
    $variant = 'nvidia-od/heap-2097152/0123456789abcdef.compute.dxil'
    $orphan = "shader-replace/$variant"
    Set-FixtureFile $nomesh "cache/shaders/$variant" 'warm cache'
    Set-FixtureFile $nomesh $orphan 'retired shader'
    $reason = [regex]::Escape("NoMesh manifest does not cover: $orphan")
    Invoke-Selection $chooseNoMesh $reason
    Invoke-Selection $chooseNoMesh $reason -Prepare
    [void](Assert-Plan $chooseMesh 'MeshEmu' $mesh -Configured)
    Remove-Item -LiteralPath (Join-Path $nomesh $orphan)

    # Even a byte-identical warm cache entry cannot replace a listed runtime shader.
    $cached = Join-Path $nomesh "cache/shaders/$variant"
    $runtimeShader = [IO.Path]::GetFullPath((Join-Path $nomesh $orphan))
    [IO.File]::Copy($cached, $runtimeShader)
    $digest = (Get-FileHash -LiteralPath $cached -Algorithm SHA256).Hash
    $listed = $identity | ConvertFrom-Json
    $listed.files | Add-Member -NotePropertyName $orphan -NotePropertyValue $digest
    Set-FixtureFile $nomesh 'nomesh-manifest.json' ($listed | ConvertTo-Json -Depth 4)
    [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh)
    Remove-Item -LiteralPath $runtimeShader
    Invoke-Selection $chooseNoMesh ([regex]::Escape("NoMesh missing: $runtimeShader"))
    if ((Get-FileHash -LiteralPath $cached -Algorithm SHA256).Hash -cne $digest) {
        throw 'NoMesh changed the cached shader.'
    }
    Set-FixtureFile $nomesh 'nomesh-manifest.json' $identity

    foreach ($prepare in $false, $true) {
        [void](Assert-Plan $chooseMesh 'MeshEmu' $mesh -Configured -Prepare:$prepare)
        [void](Assert-Plan $chooseNoMesh 'NoMesh' $nomesh -Prepare:$prepare)
    }

    # A relative root needs a filesystem location. Never reinterpret a path
    # from another provider as a file under the process working directory.
    Push-Location -LiteralPath 'Alias:\'
    try {
        Invoke-Selection @{ Root = '.\stable release' } 'A relative -Root requires a local filesystem location'
        [void](Assert-Plan $chooseMesh 'MeshEmu' $mesh -Configured)
    } finally { Pop-Location }

    # Resolve a relative installation root against the caller, not the script.
    # The warm custom profile is read-only and must survive both outcomes.
    $profileFile = [IO.FileInfo]::new($default.ConfigPath)
    Push-Location -LiteralPath $fixture
    try {
        $profileFile.IsReadOnly = $true
        $relativeMesh = @{ Root = '.\stable release'; Renderer = 'MeshEmu' }
        Set-FixtureFile $mesh "$slot/.larp-root" ''
        Invoke-Selection $relativeMesh 'source tree'
        Invoke-Selection $relativeMesh 'source tree' -Prepare
        [void](Assert-Plan @{ Root = '.\stable release'; Renderer = 'NoMesh' } 'NoMesh' $nomesh)
        Remove-Item -LiteralPath (Join-Path $mesh "$slot/.larp-root") -Force
        [void](Assert-Plan $relativeMesh 'MeshEmu' $mesh -Configured)
        [void](Assert-Plan $relativeMesh 'MeshEmu' $mesh -Configured -Prepare)
        $profileFile.Refresh()
        if (!$profileFile.IsReadOnly) { throw 'Selector changed the profile attributes.' }
    } finally {
        Pop-Location
        $profileFile.IsReadOnly = $false
    }
    foreach ($key in $oldEnv.Keys) {
        if ([Environment]::GetEnvironmentVariable($key) -cne (Join-Path $root "foreign\$key")) {
            throw "Selector modified the caller's $key."
        }
    }
    Write-Host "Renderer selection: $cases offline cases passed."
} finally {
    foreach ($key in $oldEnv.Keys) { [Environment]::SetEnvironmentVariable($key, $oldEnv[$key]) }
    if ((Test-Path -LiteralPath $fixture) -and (Resolve-Path -LiteralPath $fixture).ProviderPath -eq $fixture -and
        $fixture.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
