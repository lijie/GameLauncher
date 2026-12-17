#Requires -Version 7.0
# Upgrades the nsh CLI to the latest stable release, realigns the app's nsh
# dependencies, and checks that desktop-nsh still builds.
# On failure, roll back with: $env:NSH_VERSION = '<old version>'; irm https://nsh.dev/install.ps1 | iex
[CmdletBinding()]
param(
    [switch] $SkipTest
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$app = Join-Path $root 'desktop-nsh'

function Find-Nsh {
    $command = Get-Command nsh.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($candidate in @(
            (Join-Path $env:NSH_INSTALL_DIR 'bin\nsh.exe'),
            (Join-Path (Join-Path $env:LOCALAPPDATA 'nsh') 'bin\nsh.exe'))) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return $candidate }
    }
    throw 'nsh.exe not found. Install it from https://nsh.dev/docs/installation or add it to PATH.'
}

$nsh = Find-Nsh
$old = (& $nsh --version | Out-String).Trim()
Write-Host "Current: $old"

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

# nsh check runs `cargo check` on the app's Rust crates; fall back to the
# repo-local toolchain when cargo is not on PATH (same as build_release.ps1).
$savedCargoHome = $env:CARGO_HOME
$savedRustupHome = $env:RUSTUP_HOME
try {
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
        $localCargoHome = Join-Path $root '.local/cargo'
        $localRustupHome = Join-Path $root '.local/rustup'
        $localCargoBin = Join-Path $localCargoHome 'bin'
        if (!(Test-Path -LiteralPath (Join-Path $localCargoBin 'cargo.exe')) -or
            !(Test-Path -LiteralPath $localRustupHome -PathType Container)) {
            throw 'Install the Rust MSVC toolchain or add cargo.exe to PATH.'
        }
        $env:CARGO_HOME = $localCargoHome
        $env:RUSTUP_HOME = $localRustupHome
        $env:Path = "$localCargoBin;$env:Path"
    }

    & $nsh check $app
    if ($LASTEXITCODE) {
        Write-Host ''
        Write-Host "Check failed after upgrading to $new."
        Write-Host "Roll back with: `$env:NSH_VERSION = '$($old -replace '^nsh\s+', 'v')'; irm https://nsh.dev/install.ps1 | iex"
        exit 1
    }
    if (!$SkipTest) {
        & $nsh test $app
        if ($LASTEXITCODE) {
            Write-Host ''
            Write-Host "Tests failed after upgrading to $new."
            Write-Host "Roll back with: `$env:NSH_VERSION = '$($old -replace '^nsh\s+', 'v')'; irm https://nsh.dev/install.ps1 | iex"
            exit 1
        }
    }
} finally {
    $env:CARGO_HOME = $savedCargoHome
    $env:RUSTUP_HOME = $savedRustupHome
}

Write-Host "nsh is now $new and desktop-nsh checks out."
