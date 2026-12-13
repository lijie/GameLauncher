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
    Write-Host 'Publish tests passed (mock GitHub).'
    Test-StalePath
    Write-Host 'Stale PATH setup test passed.'
} finally {
    Get-ChildItem -LiteralPath $dir -File | Remove-Item
    Remove-Item -LiteralPath $dir
}
