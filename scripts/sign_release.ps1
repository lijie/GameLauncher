#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Version, [string]$Directory = "$PSScriptRoot/../target/packages")
$ErrorActionPreference = 'Stop'
if ($Version -cnotmatch '^\d+\.\d+\.\d+(-rc\.\d+)?$') { throw 'Invalid version' }
$zip = Join-Path $Directory "GameLauncher-$Version-windows-x64.zip"
$key = [Security.Cryptography.CngKey]::Import([Convert]::FromBase64String($env:LAUNCHER_UPDATE_PRIVATE_KEY), [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
try {
    $public = [Convert]::ToBase64String($key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    if ($public -cne $env:LAUNCHER_UPDATE_PUBLIC_KEY) { throw 'Signing key mismatch' }
    $signer = [Security.Cryptography.ECDsaCng]::new($key)
    $digest = [Security.Cryptography.IncrementalHash]::CreateHash('SHA256')
    $digest.AppendData([Text.Encoding]::UTF8.GetBytes("GameLauncher/windows-x64/$Version`n"))
    $digest.AppendData([IO.File]::ReadAllBytes($zip))
    $signature = [Convert]::ToBase64String($signer.SignHash($digest.GetHashAndReset()))
    [IO.File]::WriteAllText("$zip.sig", $signature)
    $manifest = @{version=$Version;signature=$signature} | ConvertTo-Json
    [IO.File]::WriteAllText((Join-Path $Directory 'latest.json'), $manifest)
} finally {
    if ($digest) { $digest.Dispose() }
    if ($signer) { $signer.Dispose() }
    $key.Dispose()
}
