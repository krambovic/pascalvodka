# Run with Windows PowerShell. Exercises the real packager without Cargo, DXC or NSIS.
$ErrorActionPreference = 'Stop'
$temp = [IO.Path]::GetTempPath()
$fixture = Join-Path $temp ('vodka-package-[local]-' + [guid]::NewGuid().ToString('N'))
$packager = Join-Path $fixture 'scripts\build-release.ps1'
$target = Join-Path $fixture 'target'

function Set-FixtureFile([string]$Name, [string]$Content) {
    $path = Join-Path $fixture $Name
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $Content)
}

# No commits needed. Leave status to Git so the test exercises its real porcelain output.
function git {
    if ($args[2] -eq 'rev-parse') { return 'a' * 40 }
    & git.exe @args
}

function Assert-PackageFailure([string]$Pattern) {
    try {
        & $packager -TargetDir $target -SkipBuild -SkipInstaller
    } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw }
        return
    }
    throw "Expected packaging to fail with '$Pattern'."
}

try {
    [void][IO.Directory]::CreateDirectory((Split-Path -Parent $packager))
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\build-release.ps1') -Destination $packager
    foreach ($file in @('LICENSE', 'README.md', 'scripts/get-runtimes.ps1', 'crates/larp-ultrawide/CREDITS.txt',
        'crates/larp-gpu/d3d12ma/LICENSE.txt', 'crates/larp-gpu/d3d12ma/NOTICES.txt')) {
        Set-FixtureFile $file 'fixture'
    }
    foreach ($file in @('CREDITS.md', 'Run-Pascal.cmd', 'Install.cmd', 'ambient-live.txt', 'ambient-live-defaut.txt',
        'scripts/check-install.ps1', 'scripts/import-game.ps1', 'scripts/install.ps1', 'scripts/frame-report.py',
        'third-party/meshemu/d3d12.dll', 'third-party/agility/README.md')) {
        Set-FixtureFile $file 'fixture'
    }
    $bench = 'scripts/bench.ps1'
    Set-FixtureFile $bench 'saved-log benchmark'
    Set-FixtureFile 'scripts/local-report.json' 'not for distribution'
    # Equal lengths, different final bytes: names and sizes alone cannot detect a mix-up.
    $agility = [ordered]@{
        'D3D12Core.dll' = 'agility-C'
        'd3d12SDKLayers.dll' = 'agility-L'
    }
    foreach ($name in $agility.Keys) { Set-FixtureFile "third-party/agility/$name" $agility[$name] }
    foreach ($tool in 'meshemu-conv.exe', 'dxcompiler.dll', 'meshemu-conv-licenses.txt') {
        Set-FixtureFile "third-party/meshemu/meshemu/tools/$tool" 'fixture'
    }
    $package = 'name = "larp-launcher"' + "`n" + 'version = "1.2.3"'
    $lock = 'launcher/src-tauri/Cargo.lock'
    Set-FixtureFile 'launcher/src-tauri/Cargo.toml' "[package]`n$package"
    Set-FixtureFile $lock "version = 4`n[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'launcher/src-tauri/tauri.conf.json' '{"version":"1.2.3"}'
    Set-FixtureFile 'CHANGELOG.md' "## Unreleased`n## 1.2.3 - Example"
    $linux = @('linux/setup.sh', 'linux/run.sh', 'linux/common.sh', 'linux/README.md')
    foreach ($file in $linux) { Set-FixtureFile $file 'fixture' }
    Set-FixtureFile 'linux/build.sh' 'source only'
    $rust = 'crates/larp-gpu/src/retired_shaders.rs'
    $list = 'const RETIRED: &[&str] = &['
    Set-FixtureFile $rust ($list + " // ignored`n" + '"aaaaaaaaaaaaaaaa.pixel",];')
    $shadow = '191ecaed66eea3b1.compute'
    $odName = "shader-replace/nvidia-od/$shadow.dxil"
    $shared = 'bbbbbbbbbbbbbbbb.compute'
    $direct = 'cccccccccccccccc.compute'
    $sharedMiss = "shader-replace/$shared.miss.dxil"
    $directMiss = "shader-replace/$direct.miss.dxil"
    Set-FixtureFile 'shaders/replace/common.hlsli' "#ifdef LARP_RT_MISS`n#endif"
    Set-FixtureFile "shaders/replace/$shared.hlsl" '  #include "common.hlsli" // only in the header'
    Set-FixtureFile "shaders/replace/$direct.hlsl" "#ifdef LARP_RT_MISS`n#endif"
    Set-FixtureFile 'shaders/replace/aaaaaaaaaaaaaaaa.pixel.hlsl' 'LARP_RT_MISS' # retired
    Set-FixtureFile "shaders/replace/$shadow.hlsl" 'fixture' # unrelated to common.hlsli
    foreach ($shader in 'aaaaaaaaaaaaaaaa.pixel', $shared, $direct, $shadow) {
        Set-FixtureFile "target/shader-replace/$shader.dxil" ('0' * 32)
    }
    foreach ($miss in $sharedMiss, $directMiss) { Set-FixtureFile "target/$miss" ('3' * 32) }
    Set-FixtureFile "target/$odName" ('2' * 32)
    Set-FixtureFile 'target/shader-replace/nvidia-od/bbbbbbbbbbbbbbbb.compute.dxil' 'unrelated'
    # A previous build left a fresh miss beside a source that no longer
    # requests one. The ZIP allowlist below must exclude it, not delete it.
    $unusedMiss = "shader-replace/$shadow.miss.dxil"
    Set-FixtureFile "target/$unusedMiss" ('4' * 32)
    $id = 'VODKA-BUILD-ID:aaaaaaaaaaaa-20260101000000;'
    $coreFile = 'target/x86_64-pc-windows-msvc/release/vodka.exe'
    $launcherFile = 'target/launcher/release/larp-launcher.exe'
    Set-FixtureFile $coreFile $id
    Set-FixtureFile $launcherFile $id
    & git.exe init --quiet $fixture
    if ($LASTEXITCODE) { throw 'Fixture git init failed.' }
    # Ignore only the baseline files and outputs. New inputs must remain visible.
    $baseline = Get-ChildItem -LiteralPath $fixture -Recurse -File |
        ForEach-Object { $_.FullName.Substring($fixture.Length).Replace('\', '/') }
    Set-FixtureFile '.git/info/exclude' (($baseline + '/dist/') -join "`n")
    foreach ($i in 1..7) { Set-FixtureFile "launcher/src-tauri/icons/icon-$i.png" 'draft' }
    Set-FixtureFile 'dist/VODKA-Setup.exe' 'old installer'
    Set-FixtureFile 'dist/vodka-win64.zip' 'old zip'
    Set-FixtureFile 'dist/vodka-win64/README.md' 'old folder'
    $setup = Join-Path $fixture 'dist\VODKA-Setup.exe'
    $zip = Join-Path $fixture 'dist\vodka-win64.zip'
    # A missing installer tool must be diagnosed before checking an absent
    # binary, even in a checkout whose name contains wildcard characters.
    $oldNsis = $env:MAKENSIS
    try {
        $env:MAKENSIS = 'missing-' + [guid]::NewGuid().ToString('N') + '.exe'
        try {
            & $packager -TargetDir (Join-Path $fixture 'missing') -SkipBuild
            throw 'Expected the installer preflight to fail.'
        } catch {
            if ($_.Exception.Message -notmatch 'MAKENSIS points to') { throw }
        }
    } finally {
        if ($null -eq $oldNsis) { Remove-Item -LiteralPath Env:MAKENSIS -ErrorAction SilentlyContinue }
        else { $env:MAKENSIS = $oldNsis }
    }

    # No previous shader tree can mask a missing output as an unexpected
    # file in dist. Both refusals must happen before any publication.
    foreach ($miss in $sharedMiss, $directMiss) {
        Remove-Item -LiteralPath (Join-Path $target $miss)
        Assert-PackageFailure ('Missing shader output .*' + [regex]::Escape([IO.Path]::GetFileName($miss)))
        if ([IO.File]::ReadAllText($zip) -ne 'old zip' -or
            [IO.File]::ReadAllText((Join-Path $fixture 'dist\vodka-win64\README.md')) -ne 'old folder') {
            throw "Published a package without $miss."
        }
        Set-FixtureFile "target/$miss" ('3' * 32)
    }

    # Both outputs exist and pass the timestamp checks. Hide just the
    # direct include, then restore it with its original timestamp.
    $header = Join-Path $fixture 'shaders\replace\common.hlsli'
    $hold = Join-Path $fixture 'dist\common.hlsli.keep'
    [IO.File]::Move($header, $hold)
    try {
        Assert-PackageFailure ([regex]::Escape("Missing shader include '$header' required by '$shared.hlsl'"))
        if ([IO.File]::ReadAllText((Join-Path $target "shader-replace/$shared.dxil")) -ne ('0' * 32) -or
            [IO.File]::ReadAllText((Join-Path $target $sharedMiss)) -ne ('3' * 32) -or
            [IO.File]::ReadAllText($zip) -ne 'old zip' -or
            [IO.File]::ReadAllText((Join-Path $fixture 'dist\vodka-win64\README.md')) -ne 'old folder') {
            throw 'Missing include changed the compiled pair or the published package.'
        }
    } finally { [IO.File]::Move($hold, $header) }

    $handle = [IO.File]::Open($setup, 'Open', 'Read', 'None')
    try { Assert-PackageFailure 'VODKA-Setup\.exe' } finally { $handle.Dispose() }
    if ([IO.File]::ReadAllText($zip) -ne 'old zip') { throw 'Published zip with locked installer.' }
    if ([IO.File]::ReadAllText((Join-Path $fixture 'dist\vodka-win64\README.md')) -ne 'old folder') {
        throw 'Did not restore the previous folder with locked installer.'
    }
    & {
        # Dot-source only the fixture copy, in an isolated scope, to exercise
        # the real environment helper without invoking cargo, pnpm or NSIS.
        . $packager -TargetDir $target -SkipBuild -SkipInstaller
        $key = 'VODKA_FIXTURE_' + [guid]::NewGuid().ToString('N')
        try {
            Invoke-Build $fixture @{ $key = '1' } {
                if ([Environment]::GetEnvironmentVariable($key) -ne '1') { throw 'Variable not set.' }
                $LASTEXITCODE = 0
            }
            if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Absent variable became empty.' }
            [Environment]::SetEnvironmentVariable($key, 'prior')
            try {
                Invoke-Build $fixture @{ $key = $null } {
                    if ($null -ne [Environment]::GetEnvironmentVariable($key)) { throw 'Variable not removed.' }
                    throw 'Simulated command failure.'
                }
                throw 'Ignored command failure.'
            } catch {
                if ($_.Exception.Message -ne 'Simulated command failure.') { throw }
            }
            if ([Environment]::GetEnvironmentVariable($key) -ne 'prior') { throw 'Variable not restored.' }
        } finally {
            Remove-Item -LiteralPath "Env:$key" -ErrorAction SilentlyContinue
        }
    }
    if (Test-Path -LiteralPath $setup) { throw 'Stale installer survived.' }
    $sums = [IO.File]::ReadAllText((Join-Path $fixture 'dist\SHA256SUMS.txt')).Trim()
    if ($sums -ne "$((Get-FileHash -LiteralPath $zip).Hash)  vodka-win64.zip") { throw 'Incorrect sums.' }
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        foreach ($name in $agility.Keys) {
            $entry = $archive.GetEntry("D3D12/$name")
            if (-not $entry) { throw "Missing D3D12/$name in ZIP." }
            $stream = $entry.Open()
            try {
                foreach ($byte in [Text.Encoding]::UTF8.GetBytes($agility[$name])) {
                    if ($stream.ReadByte() -ne $byte) { throw "Wrong bytes for D3D12/$name in ZIP." }
                }
                if ($stream.ReadByte() -ne -1) { throw "Trailing bytes for D3D12/$name in ZIP." }
            } finally { $stream.Dispose() }
        }
        if (@($archive.Entries.FullName -ceq $bench).Count -ne 1 -or
            -not $archive.GetEntry('scripts/frame-report.py') -or $archive.GetEntry('scripts/local-report.json')) {
            throw 'Expected both reporting tools and no local report in ZIP.'
        }
        $reader = [IO.StreamReader]::new($archive.GetEntry($bench).Open())
        try {
            if ($reader.ReadToEnd() -cne 'saved-log benchmark') { throw 'Wrong benchmark in ZIP.' }
        } finally { $reader.Dispose() }
        $scripts = @($archive.Entries.FullName -like 'linux/*')
        if (Compare-Object $linux $scripts) { throw "Unexpected Linux files: $scripts" }
        $shaders = @($archive.Entries.FullName -like 'shader-replace/*')
        $expected = @("shader-replace/$shared.dxil", "shader-replace/$direct.dxil", $sharedMiss, $directMiss,
            "shader-replace/$shadow.dxil", $odName)
        if (Compare-Object $expected $shaders) {
            throw "Unexpected packaged shaders: $shaders"
        }
        $reader = [IO.StreamReader]::new($archive.GetEntry($odName).Open())
        try {
            if ($reader.ReadToEnd() -ne ('2' * 32)) { throw 'Wrong Blackwell shader in ZIP.' }
        } finally { $reader.Dispose() }
    } finally { $archive.Dispose() }

    if ([IO.File]::ReadAllText((Join-Path $target $unusedMiss)) -ne ('4' * 32)) {
        throw 'Packaging changed an unrequested local miss.'
    }
    $odPath = Join-Path $fixture "target/$odName"
    Remove-Item -LiteralPath $odPath
    Assert-PackageFailure 'Missing shader output .*nvidia-od'
    Set-FixtureFile "target/$odName" 'short'
    Assert-PackageFailure 'nvidia-od.*incomplete or stale'
    Set-FixtureFile "target/$odName" ('0' * 32)
    Assert-PackageFailure 'identical to the optimized shader'
    Set-FixtureFile "target/$odName" ('2' * 32)
    [IO.File]::SetLastWriteTimeUtc($odPath, [DateTime]::UtcNow.AddDays(-1))
    Assert-PackageFailure 'nvidia-od.*incomplete or stale'
    Set-FixtureFile "target/$odName" ('2' * 32)
    $extra = 'dist/vodka-win64/shader-replace/nvidia-od/bbbbbbbbbbbbbbbb.compute.dxil'
    Set-FixtureFile $extra 'user file'
    Assert-PackageFailure 'Move .*nvidia-od.*bbbbbbbbbbbbbbbb'
    Remove-Item -LiteralPath (Join-Path $fixture $extra)

    # A repeated stamp is allowed, but conflicting core IDs and a launcher
    # from another build of this same commit must still fail before staging.
    $other = $id.Replace('20260101000000', '20260101000001')
    Set-FixtureFile $coreFile ($id + $other)
    Assert-PackageFailure 'was not built by this script'
    Set-FixtureFile $coreFile ($id + $id)
    Set-FixtureFile $launcherFile $other
    Assert-PackageFailure 'vodka-launcher\.exe has build ID'
    Set-FixtureFile $launcherFile $id

    # Count only pre-archive core reads in the fixture copy, not the
    # independent verification of the bytes inside the finished ZIP.
    $original = [IO.File]::ReadAllText($packager)
    $coreReads = [Collections.Generic.List[string]]::new()
    $site = '[IO.File]::ReadAllBytes($exe)'
    $probe = '[IO.File]::ReadAllBytes($($coreReads.Add($exe); $exe))'
    try {
        [IO.File]::WriteAllText($packager, $original.Replace($site, $probe))
        & $packager -TargetDir $target -SkipBuild -SkipInstaller
        if ($coreReads.Count -ne 1) { throw "Expected one core stamp read, got $($coreReads.Count)." }
    } finally { [IO.File]::WriteAllText($packager, $original) }

    Set-FixtureFile $lock ("[[package]]`n$package" -replace '1\.2\.3', '1.2.4')
    Assert-PackageFailure 'Versions disagree: .*Cargo\.lock=1\.2\.4'
    Set-FixtureFile $lock ("[[package]]`n$package" -replace 'larp-launcher', 'other')
    Assert-PackageFailure 'Expected one larp-launcher package'
    Set-FixtureFile $lock "[[package]]`n$package"
    Set-FixtureFile 'launcher/package.json' '{}'
    Assert-PackageFailure 'Versions disagree'
    Set-FixtureFile 'launcher/package.json' '{"version":"1.2.3"}'
    foreach ($bad in 'missing', "$list];", ($list + '"aaaaaaaaaaaaaaaa.pixel", UNKNOWN];')) {
        Set-FixtureFile $rust $bad
        Assert-PackageFailure 'RETIRED'
    }
    Set-FixtureFile $rust ($list + '"aaaaaaaaaaaaaaaa.pixel"];')
    Set-FixtureFile 'launcher/src-tauri/icons/icon-8.png' 'unexpected'
    Assert-PackageFailure '\?\? launcher/src-tauri/icons/icon-8\.png'
    Remove-Item -LiteralPath (Join-Path $fixture 'launcher/src-tauri/icons/icon-8.png')
    Set-FixtureFile 'shaders/replace/local.hlsli' 'untracked'
    Assert-PackageFailure '\?\? shaders/replace/local\.hlsli'
    foreach ($shader in $shared, $direct) { Set-FixtureFile "target/shader-replace/$shader.dxil" ('1' * 32) }
    foreach ($miss in $sharedMiss, $directMiss) { Set-FixtureFile "target/$miss" ('3' * 32) }
    Set-FixtureFile "target/shader-replace/$shadow.dxil" ('0' * 32)
    Set-FixtureFile "target/$odName" ('2' * 32)
    & $packager -TargetDir $target -SkipBuild -SkipInstaller -AllowDirty
    Write-Host 'Release packaging checks passed.'
} finally {
    if ((Test-Path -LiteralPath $fixture) -and (Resolve-Path -LiteralPath $fixture).ProviderPath -eq $fixture -and
        $fixture.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase)) {
        Remove-Item -LiteralPath $fixture -Recurse -Force
    }
}
