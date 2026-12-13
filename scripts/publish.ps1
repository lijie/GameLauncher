#Requires -Version 7.0
param(
    [Parameter(Position=0)][ValidatePattern('^(HEAD|[a-f0-9]{4,40})$')][string]$Commit = 'HEAD',
    [switch]$DryRun
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/publish_common.ps1"
$root = (Resolve-Path "$PSScriptRoot/..").Path
$timer = [Diagnostics.Stopwatch]::StartNew()
$saved = @{}
foreach ($name in 'Path','CARGO_HOME','RUSTUP_HOME','CARGO_TARGET_DIR','LAUNCHER_UPDATE_PRIVATE_KEY','LAUNCHER_UPDATE_PUBLIC_KEY') {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name)
}
$work = Join-Path $root "target/publish-$([guid]::NewGuid().ToString('N'))"
$added = $logging = $false
$lock = $null
Push-Location $root
try {
    Initialize-Toolchain $root
    $sha = git rev-parse --verify --end-of-options "$Commit^{commit}"
    if ($LASTEXITCODE) { throw 'Unknown or ambiguous commit' }
    $manifest = git show "$($sha):Cargo.toml"
    if ($LASTEXITCODE) { throw 'Cannot read Cargo.toml' }
    $version = ($manifest | Select-String '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    if ($version -cnotmatch $versionPattern) { throw "Invalid version $version" }
    $tag = "v$version"
    $base = if ($DryRun) { 'target/releases/dry-run' } else { 'target/releases' }
    $out = Join-Path $root "$base/$tag"
    [IO.Directory]::CreateDirectory($out) | Out-Null
    $lock = [IO.File]::Open("$out/publish.lock",'OpenOrCreate','ReadWrite','None')
    Start-Transcript -LiteralPath "$out/publish.log" -Append | Out-Null
    $logging = $true
    Write-Host "$tag @ $sha (DryRun=$DryRun)"
    $env:LAUNCHER_UPDATE_PRIVATE_KEY = $null
    if (Test-Path -LiteralPath $keyPath) {
        $private = Read-SigningKey
    } elseif ($DryRun) {
        Write-Warning 'Temporary test key. Do not distribute this build.'
        $private = New-SigningKey
    } else { throw 'Missing signing key. Run scripts/setup_publish.ps1 first.' }
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = Get-PublicKey $private
    if (!$DryRun) {
        if ($saved.LAUNCHER_UPDATE_PUBLIC_KEY -and $saved.LAUNCHER_UPDATE_PUBLIC_KEY -cne $env:LAUNCHER_UPDATE_PUBLIC_KEY) {
            throw 'Signing key differs from LAUNCHER_UPDATE_PUBLIC_KEY'
        }
        Initialize-GitHubCli
        . "$PSScriptRoot/github_release.ps1"
        Assert-RemoteCommit $sha
        Get-ReleaseState $tag $sha | Out-Null
    }
    git worktree add --detach $work $sha
    if ($LASTEXITCODE) { throw 'Cannot create worktree' }
    $added = $true
    $env:CARGO_TARGET_DIR = "$work/target"
    Push-Location $work
    try {
        ./scripts/sync_version.ps1 -Tag $tag
        ./scripts/build_release.ps1 -OutputDirectory $out
        cargo test --locked --workspace
        if ($LASTEXITCODE) { throw 'Workspace tests failed' }
    } finally { Pop-Location }
    $env:LAUNCHER_UPDATE_PRIVATE_KEY = $private
    try { & "$PSScriptRoot/sign_release.ps1" -Version $version -Directory $out }
    finally { $env:LAUNCHER_UPDATE_PRIVATE_KEY = $null }
    if (!$DryRun) { Publish-Release $tag $sha $out }
    Write-Host "$tag @ $sha completed in $($timer.Elapsed). Files: $out"
} catch {
    Write-Host "Failed: $($_.Exception.Message)"
    throw
} finally {
    if ($added) {
        git worktree remove --force $work
        if ($LASTEXITCODE) { Write-Warning "Could not remove temporary worktree $work" }
    }
    foreach ($name in $saved.Keys) { [Environment]::SetEnvironmentVariable($name,$saved[$name]) }
    if ($logging) { Stop-Transcript | Out-Null }
    if ($lock) { $lock.Dispose() }
    Pop-Location
}
