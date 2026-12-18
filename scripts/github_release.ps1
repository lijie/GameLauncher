#Requires -Version 7.0
# All requests explicitly target the same repository as the desktop updater.
function Invoke-GitHub {
    if ($env:GH_HOST -and $env:GH_HOST -ne 'github.com') { throw 'Expected GH_HOST=github.com' }
    # gh writes UTF-8. A Windows console may default to a legacy code page (e.g. GBK),
    # which corrupts non-ASCII output such as release bodies before ConvertFrom-Json.
    $encoding = [Console]::OutputEncoding
    try {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $result = gh.exe @args
        $code = $LASTEXITCODE
    } finally {
        [Console]::OutputEncoding = $encoding
    }
    if ($code) { throw "GitHub command failed: gh $($args[0]) $($args[1])" }
    $result
}

function Update-ReleaseOrigin([switch]$CheckPush) {
    $url = git remote get-url origin
    $expected = '^(https://github\.com/|git@github\.com:)lijie/GameLauncher(\.git)?$'
    if ($LASTEXITCODE -or $url -notmatch $expected) {
        throw 'Expected origin to point to github.com/lijie/GameLauncher'
    }
    if ($CheckPush) {
        $urls = @(git remote get-url --push --all origin)
        if ($LASTEXITCODE -or $urls.Count -ne 1 -or $urls[0] -notmatch $expected) {
            throw 'Expected a single push URL for github.com/lijie/GameLauncher'
        }
    }
    Invoke-GitHub auth status --active --hostname github.com | Out-Null
    git fetch --no-tags --prune origin '+refs/heads/*:refs/remotes/origin/*'
    if ($LASTEXITCODE) { throw 'Cannot refresh origin' }
}

function Assert-RemoteCommit($Sha) {
    Update-ReleaseOrigin
    $branches = git for-each-ref "--contains=$Sha" '--format=%(refname)' refs/remotes/origin/
    if ($LASTEXITCODE -or !$branches) { throw "Push $Sha to an origin branch before publishing" }
}

function Assert-NewVersion($Tag, $Latest) {
    if ($Tag.Contains('-rc.') -or !$Latest) { return }
    if ($Latest -cnotmatch '^v[0-9]+\.[0-9]+\.[0-9]+$' -or
        [version]$Tag.Substring(1) -le [version]$Latest.Substring(1)) {
        throw "$Tag must be newer than Latest ($Latest)"
    }
}

function Get-ReleaseState($Tag, $Sha) {
    $tags = @(Invoke-GitHub api --paginate "repos/$repository/tags?per_page=100" --jq '.[] | @json')
    $remote = ($tags | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object name -ceq $Tag).commit.sha
    if ($remote -and $remote -ne $Sha) {
        throw "$Tag points to another commit"
    }
    # The releases list includes drafts for collaborators with push access.
    $lines = @(Invoke-GitHub api --paginate "repos/$repository/releases?per_page=100" --jq '.[] | @json')
    $releases = @($lines | ForEach-Object { $_ | ConvertFrom-Json })
    $matching = @($releases | Where-Object tag_name -eq $Tag)
    if ($matching.Count -gt 1) { throw "Multiple releases for $Tag" }
    $draft = $matching[0]
    if ($draft -and (!$draft.draft -or $draft.target_commitish -ne $Sha -or $draft.tag_name -cne $Tag)) {
        throw "$Tag already published or draft belongs to another commit"
    }
    if (!$Tag.Contains('-rc.') -and ($releases | Where-Object { !$_.draft -and !$_.prerelease })) {
        $latest = Invoke-GitHub release view --repo $repository --json tagName --jq .tagName
        if (!$latest) { throw 'Cannot determine Latest' }
        Assert-NewVersion $Tag $latest
    }
    $draft
}

function Publish-Release($Tag, $Sha, $Directory) {
    $rc = $Tag.Contains('-rc.')
    $zip = "GameLauncher-$($Tag.Substring(1))-windows-x64.zip"
    $names = @($zip, "$zip.sig", 'latest.json')
    $files = foreach ($name in $names) { Get-Item -LiteralPath (Join-Path $Directory $name) }
    $draft = Get-ReleaseState $Tag $Sha
    if (!$draft) {
        Invoke-GitHub release create $Tag --repo $repository --draft --target $Sha --generate-notes | Out-Null
        $draft = Get-ReleaseState $Tag $Sha
    }
    if (!$draft -or ($draft.assets | Where-Object { $_.name -cnotin $names })) {
        throw "Missing draft or unexpected draft assets for $Tag"
    }
    # A retry may have rebuilt a different ZIP. Replace all three as a set.
    $paths = $files.FullName
    Invoke-GitHub release upload $Tag --repo $repository --clobber @paths | Out-Null
    $ready = Get-ReleaseState $Tag $Sha
    if (!$ready -or $ready.id -ne $draft.id -or $ready.assets.Count -ne 3) {
        throw 'Draft changed or upload incomplete'
    }
    foreach ($file in $files) {
        $asset = $ready.assets | Where-Object name -ceq $file.Name
        if (!$asset -or $asset.state -ne 'uploaded' -or $asset.size -ne $file.Length -or
            ($asset.digest -and $asset.digest -ne "sha256:$((Get-FileHash -LiteralPath $file.FullName).Hash)")) {
            throw "Upload verification failed for $($file.Name)"
        }
    }
    $flags = if ($rc) { @('--prerelease','--latest=false') } else { @('--prerelease=false','--latest') }
    Invoke-GitHub release edit $Tag --repo $repository --draft=false @flags
    Write-Host "https://github.com/$repository/releases/tag/$Tag"
}
