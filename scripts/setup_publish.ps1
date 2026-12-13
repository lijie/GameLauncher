#Requires -Version 7.0
param([switch]$Generate, [switch]$Import)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/publish_common.ps1"
if ($Generate -and $Import) { throw 'Choose either -Generate or -Import' }
$root = (Resolve-Path "$PSScriptRoot/..").Path
$oldPath = $env:Path
$oldCargo = $env:CARGO_HOME
$oldRust = $env:RUSTUP_HOME
try {
    Initialize-Toolchain $root
    $rust = rustc.exe -vV
    if ($LASTEXITCODE -or $rust -notcontains 'host: x86_64-pc-windows-msvc') { throw 'Install Rust x86_64-pc-windows-msvc' }
    Initialize-GitHubCli -Install
    gh.exe auth status --hostname github.com --active
    if ($LASTEXITCODE) {
        gh.exe auth login --hostname github.com --web
        if ($LASTEXITCODE) { throw 'GitHub login failed' }
    }
    $permission = gh.exe repo view $repository --json viewerPermission --jq .viewerPermission
    if ($LASTEXITCODE -or $permission -notin 'ADMIN','MAINTAIN','WRITE') { throw "Need write access to $repository" }

    if ((Test-Path -LiteralPath $keyPath) -and !$Import -and !$Generate) {
        $private = Read-SigningKey
    } else {
        if (!$Import -and !$Generate) {
            $choice = Read-Host 'Import existing key [I] or generate a new key [G]?'
            if ($choice -notin 'I','G') { throw 'Cancelled' }
            $Generate = $choice -eq 'G'
        }
        if ($Generate) {
            Write-Warning 'A new key breaks updates for clients signed with the previous key. Keep an offline backup.'
            if ((Read-Host 'Type GENERATE to continue') -cne 'GENERATE') { throw 'Cancelled' }
            $private = New-SigningKey
        } else {
            $secret = Read-Host 'Existing Base64 ECDSA P-256 CNG private blob' -AsSecureString
            $private = [Net.NetworkCredential]::new('', $secret).Password.Trim()
        }
        Save-SigningKey $private
        Write-Host 'Keep an encrypted backup using scripts/backup_publish_key.ps1 -Output <file>.'
    }
    Write-Host "DPAPI: $keyPath"
    Write-Host "LAUNCHER_UPDATE_PUBLIC_KEY=$(Get-PublicKey $private)"
    Write-Host 'If you previously signed releases, verify the public key matches before publishing.'
} finally {
    $env:Path = $oldPath
    $env:CARGO_HOME = $oldCargo
    $env:RUSTUP_HOME = $oldRust
}
