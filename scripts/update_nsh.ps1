#Requires -Version 7.0
# Upgrades the nsh CLI to the latest stable release, realigns the app's nsh
# dependencies, and checks that desktop still builds.
# On failure, roll back with: $env:NSH_VERSION = '<old version>'; irm https://nsh.dev/install.ps1 | iex
[CmdletBinding()]
param(
    [switch] $SkipTest
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'publish_common.ps1')
$app = Join-Path $root 'desktop'

$nsh = Resolve-Nsh
$old = (& $nsh --version | Out-String).Trim()
Write-Host "Current: $old"

function Show-RollbackHint([string] $Message) {
    Write-Host ''
    Write-Host $Message
    Write-Host "Roll back with: `$env:NSH_VERSION = '$($old -replace '^nsh\s+', 'v')'; irm https://nsh.dev/install.ps1 | iex"
}

& $nsh upgrade stable
if ($LASTEXITCODE) { throw 'nsh upgrade stable failed.' }

$new = (& $nsh --version | Out-String).Trim()
Write-Host "Upgraded: $new"

# nsh update raises desktop-native's nsh crate requirements (nsh-core, nsh-base,
# ...) to this nsh's version and refreshes its nshm copies (nsh.lock).
Push-Location $app
try {
    & $nsh update
    if ($LASTEXITCODE) { throw 'nsh update failed.' }
} finally { Pop-Location }

# nsh check runs `cargo check` on the app's Rust crates.
$savedPath = $env:Path
$savedCargoHome = $env:CARGO_HOME
$savedRustupHome = $env:RUSTUP_HOME
try {
    Initialize-Toolchain $root
    & $nsh check $app
    if ($LASTEXITCODE) {
        Show-RollbackHint "Check failed after upgrading to $new."
        exit 1
    }
    if (!$SkipTest) {
        & $nsh test $app
        if ($LASTEXITCODE) {
            Show-RollbackHint "Tests failed after upgrading to $new."
            exit 1
        }
    }
} finally {
    $env:Path = $savedPath
    $env:CARGO_HOME = $savedCargoHome
    $env:RUSTUP_HOME = $savedRustupHome
}

Write-Host "nsh is now $new and desktop checks out."
