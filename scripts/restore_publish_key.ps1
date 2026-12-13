#Requires -Version 7.2
param([Parameter(Mandatory)][string]$InputFile, [switch]$VerifyOnly)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/publish_key_backup.ps1"
$path = (Get-Item -LiteralPath $InputFile -ErrorAction Stop).FullName
$password = Read-Host 'Backup password' -AsSecureString
$private = Read-Backup $path $password
$public = Get-PublicKey $private
Write-Host "LAUNCHER_UPDATE_PUBLIC_KEY=$public"
if ($VerifyOnly) {
    if ($env:LAUNCHER_UPDATE_PUBLIC_KEY -and $public -cne $env:LAUNCHER_UPDATE_PUBLIC_KEY) {
        throw 'Key differs from LAUNCHER_UPDATE_PUBLIC_KEY'
    }
    Write-Host 'Backup verified. No key was written.'
    return
}
Save-SigningKey $private
Write-Host "Restored signing key: $keyPath"
