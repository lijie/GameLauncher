#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/publish_common.ps1"
. "$PSScriptRoot/github_release.ps1"

function Assert-Fails([scriptblock]$Action, $Expected) {
    try { & $Action } catch {
        if ($_.Exception.Message -like "*$Expected*") { return }
        throw
    }
    throw "Expected failure: $Expected"
}


# Exercise setup in a stale shell without contacting GitHub or installing software.
function Test-StalePath {
    $original = $env:Path
    $programFiles = $env:ProgramFiles
    $fixture = Join-Path $dir 'GitHub CLI'
    [IO.Directory]::CreateDirectory($fixture) | Out-Null
    try {
        $env:ProgramFiles = $dir
        $env:Path = (($original -split ';') | Where-Object { $_ -and !(Test-Path -LiteralPath "$_/gh.exe") }) -join ';'
        # Use a real executable for command discovery, intercept all actual gh calls.
        Copy-Item "$env:SystemRoot/System32/where.exe" "$fixture/gh.exe"
        function winget.exe { throw 'Unexpected reinstall' }
        function gh.exe {
            if ($args[0] -eq '--version') { $global:LASTEXITCODE = 0; return }
            if ($args[0] -ne 'auth' -or !(Get-Command gh.exe -CommandType Application -ErrorAction SilentlyContinue)) { throw 'Unexpected gh call' }
            throw 'Reached auth check'
        }
        Assert-Fails { & "$PSScriptRoot/setup_publish.ps1" } 'Reached auth check'
        # winget may report "no upgrade" even when gh is now available.
        $probe = @{ count = 0 }
        function Find-GitHubCli { $probe.count++; return $probe.count -gt 1 }
        function winget.exe { $global:LASTEXITCODE = 1 }
        Initialize-GitHubCli -Install
        function Find-GitHubCli { return $false }
        Assert-Fails { Initialize-GitHubCli -Install } 'Cannot locate gh.exe'
    } finally {
        $env:ProgramFiles = $programFiles
        $env:Path = $original
        Remove-Item -LiteralPath "$fixture/gh.exe" -ErrorAction SilentlyContinue
        Remove-Item -LiteralPath $fixture
    }
}
# No network or real credentials. Model the GitHub CLI boundary.
function gh.exe {
    $global:LASTEXITCODE = 0
    $cmd = "$($args[0]) $($args[1])"
    switch ($cmd) {
        'api --paginate' {
            if ($args[2] -like '*/tags?*') {
                if ($state.remote) { @{name=$tag;commit=@{sha=$state.remote}} | ConvertTo-Json -Compress }
                return
            }
            if ($state.draft) { $state.draft | ConvertTo-Json -Depth 5 -Compress }
            if (!$state.first) { '{"tag_name":"v0.1.0","draft":false,"prerelease":false}' }
        }
        'release view' { 'v0.1.0' }
        'release create' {
            if ($state.draft -or '--generate-notes' -notin $args -or '--draft' -notin $args) { throw 'Unexpected create' }
            $state.draft = @{id=42;tag_name=$args[2];draft=$true;target_commitish=$args[($args.IndexOf('--target')+1)];assets=@()}
        }
        'release upload' {
            if (!$state.draft.draft -or '--clobber' -notin $args) { throw 'Unsafe upload' }
            $state.draft.assets = @(foreach ($path in $args[-3..-1]) {
                $item = Get-Item -LiteralPath $path
                @{name=$item.Name;size=$item.Length;state='uploaded';digest="sha256:$((Get-FileHash $path).Hash)"}
            })
            if ($state.interrupt) { $state.draft.assets = @($state.draft.assets[0]) }
        }
        'release edit' {
            if ('--draft=false' -notin $args) { throw 'Expected publish' }
            $state.flags = $args
            $state.draft.draft = $false
        }
        default { throw "Unexpected command $cmd" }
    }
}

# Runs sync_version.ps1 against a fixture checkout; cargo is stubbed.
function Test-SyncVersion {
    $sandbox = Join-Path $dir 'sync'
    [IO.Directory]::CreateDirectory("$sandbox/scripts") | Out-Null
    [IO.Directory]::CreateDirectory("$sandbox/desktop/ext/desktop-native") | Out-Null
    Copy-Item "$PSScriptRoot/sync_version.ps1" "$sandbox/scripts"
    [IO.File]::WriteAllText("$sandbox/Cargo.toml", "[package]`nname = `"game-launcher`"`nversion = `"1.2.3`"`n")
    [IO.File]::WriteAllText("$sandbox/desktop/nsh.json", "{`n  `"name`": `"Game`",`n  `"id`": `"com.example.game`",`n  `"version`": `"0.1.0`"`n}`n")
    [IO.File]::WriteAllText("$sandbox/desktop/nsh.lock", "{`n  `"version`": 2,`n  `"packages`": [`n    {`n      `"name`": `"desktop-native`",`n      `"version`": `"0.1.0`",`n      `"path`": `"ext/desktop-native`",`n      `"module`": `"desktop-native`"`n    }`n  ]`n}`n")
    [IO.File]::WriteAllText("$sandbox/desktop/ext/desktop-native/Cargo.toml", "[package]`nname = `"desktop-native`"`nversion = `"0.1.0`"`n")
    $global:cargoCalls = [Collections.Generic.List[string]]::new()
    function cargo { $global:cargoCalls.Add(($args -join ' ')); $global:LASTEXITCODE = 0 }
    try {
        Assert-Fails { & "$sandbox/scripts/sync_version.ps1" -Tag 'v9.9.9' } 'Tag must be v1.2.3'
        & "$sandbox/scripts/sync_version.ps1" -Tag 'v1.2.3'
        if ((Get-Content -Raw "$sandbox/desktop/nsh.json") -notmatch '"version": "1\.2\.3"') { throw 'nsh.json not synced' }
        if ((Get-Content -Raw "$sandbox/desktop/nsh.lock") -notmatch '"name": "desktop-native",\s+"version": "1\.2\.3"') { throw 'nsh.lock not synced' }
        if ((Get-Content -Raw "$sandbox/desktop/ext/desktop-native/Cargo.toml") -notmatch '(?m)^version = "1\.2\.3"') { throw 'nshm crate not synced' }
        if ($global:cargoCalls.Count -ne 2 -or $global:cargoCalls[0] -notlike 'tree --workspace*' -or $global:cargoCalls[1] -notlike 'tree --depth 0*') {
            throw "Unexpected cargo calls: $($global:cargoCalls -join '; ')"
        }
    } finally {
        Remove-Item Function:\cargo -ErrorAction SilentlyContinue
    }
    Write-Host 'Version sync test passed.'
}

# nsh.exe lookup falls back to the install environment variable and LOCALAPPDATA.
function Test-FindNsh {
    $savedPath = $env:Path
    $savedInstall = $env:NSH_INSTALL_DIR
    $savedLocal = $env:LOCALAPPDATA
    $fake = Join-Path $dir 'nsh-fake'
    [IO.Directory]::CreateDirectory("$fake/install/bin") | Out-Null
    [IO.Directory]::CreateDirectory("$fake/local/nsh/bin") | Out-Null
    Set-Content "$fake/install/bin/nsh.exe" ''
    Set-Content "$fake/local/nsh/bin/nsh.exe" ''
    try {
        $env:Path = "$env:SystemRoot\System32"
        $env:NSH_INSTALL_DIR = "$fake/install"
        $env:LOCALAPPDATA = "$fake/local"
        if ((Resolve-Path (Find-Nsh)).Path -ne (Resolve-Path "$fake/install/bin/nsh.exe").Path) { throw "Expected NSH_INSTALL_DIR lookup, got $(Find-Nsh)" }
        $env:NSH_INSTALL_DIR = $null
        if ((Resolve-Path (Find-Nsh)).Path -ne (Resolve-Path "$fake/local/nsh/bin/nsh.exe").Path) { throw "Expected LOCALAPPDATA lookup, got $(Find-Nsh)" }
        Remove-Item "$fake/local/nsh/bin/nsh.exe"
        if (Find-Nsh) { throw 'Expected no nsh when none is installed' }
    } finally {
        $env:Path = $savedPath
        $env:NSH_INSTALL_DIR = $savedInstall
        $env:LOCALAPPDATA = $savedLocal
    }
    Write-Host 'nsh lookup test passed.'
}

# gh emits UTF-8; a legacy console code page must not corrupt release bodies.
function Test-GitHubEncoding {
    $fixture = Join-Path $dir 'gh-utf8'
    [IO.Directory]::CreateDirectory($fixture) | Out-Null
    # Add-Type cannot emit a console exe here; the .NET Framework compiler is always present on Windows.
    $source = Join-Path $fixture 'gh.cs'
    [IO.File]::WriteAllText($source, @'
using System;
using System.Text;
public static class GhUtf8Fixture {
    public static void Main() {
        var text = "{\"name\":\"" + (char)0x652F + (char)0x6301 + " Windows\"}" + (char)10;
        var bytes = Encoding.UTF8.GetBytes(text);
        using (var stdout = Console.OpenStandardOutput()) { stdout.Write(bytes, 0, bytes.Length); }
    }
}
'@)
    & "$env:SystemRoot/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo "/out:$fixture/gh.exe" $source
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath "$fixture/gh.exe")) { throw 'Cannot build gh fixture' }
    $mock = Get-Item Function:\gh.exe
    $savedPath = $env:Path
    $savedEncoding = [Console]::OutputEncoding
    try {
        Remove-Item Function:\gh.exe
        $env:Path = "$fixture;$savedPath"
        [Console]::OutputEncoding = [Text.Encoding]::GetEncoding(936)
        $line = Invoke-GitHub api test
        if ((($line | ConvertFrom-Json).name) -cne '支持 Windows') { throw "Corrupted gh output: $line" }
        if ([Console]::OutputEncoding.CodePage -ne 936) { throw 'Console encoding not restored' }
    } finally {
        Set-Item Function:\gh.exe $mock.ScriptBlock
        $env:Path = $savedPath
        [Console]::OutputEncoding = $savedEncoding
    }
}

$dir = Join-Path $PSScriptRoot "../target/publish-test-$([guid]::NewGuid())"
[IO.Directory]::CreateDirectory($dir) | Out-Null
try {
    $keyPath = "$dir/test.dpapi"
    $private = New-SigningKey
    ConvertTo-SecureString $private -AsPlainText -Force | ConvertFrom-SecureString | Set-Content -NoNewline $keyPath
    if ((Get-PublicKey (Read-SigningKey)) -cne (Get-PublicKey $private)) { throw 'DPAPI round trip failed' }
    foreach ($case in @{Part='patch';Next='1.9.10'}, @{Part='minor';Next='1.10.0'}, @{Part='major';Next='2.0.0'}) {
        if ((Get-BumpedVersion '1.9.9' $case.Part) -cne $case.Next) { throw "Wrong bump: $($case.Part)" }
    }
    Assert-Fails { Get-BumpedVersion '1.0.0-rc.1' patch } 'stable version'
    Assert-Fails { & "$PSScriptRoot/publish.ps1" abcd -Bump patch -DryRun } 'only supports HEAD'
    Assert-NewVersion v0.10.0 v0.9.0
    Assert-Fails { Assert-NewVersion v0.9.0 v0.10.0 } 'must be newer'
    Assert-Fails { Assert-NewVersion v1.0.0 v1.0.0 } 'must be newer'
    foreach ($tag in 'v0.1.0','v0.2.0','v0.2.0-rc.1') {
        $zip = "GameLauncher-$($tag.Substring(1))-windows-x64.zip"
        foreach ($name in $zip,"$zip.sig",'latest.json') { Set-Content "$dir/$name" 'fixture' }
        $state = @{remote='wrong';interrupt=$true;first=($tag -eq 'v0.1.0')}
        Assert-Fails { Publish-Release $tag abc $dir } 'points to another commit'
        $state.remote = $null
        Assert-Fails { Publish-Release $tag abc $dir } 'upload incomplete'
        Assert-Fails { Publish-Release $tag def $dir } 'another commit'
        $state.interrupt = $false
        Publish-Release $tag abc $dir
        $flag = if ($tag.Contains('-rc.')) { '--latest=false' } else { '--latest' }
        if ($flag -notin $state.flags) { throw "Expected $flag" }
        Assert-Fails { Publish-Release $tag abc $dir } 'already published'
    }
    Test-SyncVersion
    Test-FindNsh
    Test-GitHubEncoding
    Write-Host 'Publish tests passed (mock GitHub).'
    Test-StalePath
    Write-Host 'Stale PATH setup test passed.'
} finally {
    Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
}
