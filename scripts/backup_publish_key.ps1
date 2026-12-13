#Requires -Version 7.2
param([Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/publish_key_backup.ps1"
$path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if (Test-Path -LiteralPath $path) { throw 'Destination exists. Choose a new backup file.' }
if (!(Test-Path -LiteralPath $keyPath -PathType Leaf)) { throw 'No signing key found for this user.' }
$password = Read-Host 'New backup password (at least 16 characters)' -AsSecureString
if ($password.Length -lt 16) { throw 'Password too short' }
$confirm = Read-Host 'Confirm backup password' -AsSecureString
if (![string]::Equals([Net.NetworkCredential]::new('', $password).Password,
    [Net.NetworkCredential]::new('', $confirm).Password, [StringComparison]::Ordinal)) {
    throw 'Passwords do not match'
}
$private = Read-SigningKey
$public = Get-PublicKey $private
$data = Protect-Backup $private $password
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path)) | Out-Null
$tmp = "$path.$([guid]::NewGuid()).tmp"
try {
    [IO.File]::WriteAllBytes($tmp,$data)
    if ((Read-Backup $tmp $confirm) -cne $private) { throw 'Backup verification failed' }
    [IO.File]::Move($tmp,$path)
} finally { [IO.File]::Delete($tmp) }
Write-Host "Verified encrypted backup: $path"
Write-Host "LAUNCHER_UPDATE_PUBLIC_KEY=$public"
