#Requires -Version 7.2
using namespace System.Security.Cryptography
. "$PSScriptRoot/publish_common.ps1"

# GLK1: magic (4), salt (16), nonce (12), tag (16), P-256 CNG private blob (104).
$magic = [Text.Encoding]::ASCII.GetBytes('GLK1')

function New-BackupCipher([securestring]$Password, [byte[]]$Salt) {
    $text = [Net.NetworkCredential]::new('', $Password).Password
    $bytes = [Text.Encoding]::UTF8.GetBytes($text)
    $derived = $null
    try {
        $derived = [Rfc2898DeriveBytes]::Pbkdf2($bytes,$Salt,600000,[HashAlgorithmName]::SHA256,32)
        if ([Environment]::Version.Major -ge 8) { return [AesGcm]::new($derived,16) }
        [AesGcm]::new($derived)
    } finally {
        [Array]::Clear($bytes,0,$bytes.Length)
        if ($derived) { [Array]::Clear($derived,0,$derived.Length) }
    }
}

function Protect-Backup($Private, [securestring]$Password) {
    $salt = [RandomNumberGenerator]::GetBytes(16)
    $nonce = [RandomNumberGenerator]::GetBytes(12)
    $tag = [byte[]]::new(16)
    $ciphertext = [byte[]]::new(104)
    $cipher = New-BackupCipher $Password $salt
    $plain = [Convert]::FromBase64String($Private)
    try {
        $cipher.Encrypt($nonce,$plain,$ciphertext,$tag,$magic)
        return ,([byte[]]($magic + $salt + $nonce + $tag + $ciphertext))
    } finally {
        [Array]::Clear($plain,0,$plain.Length)
        $cipher.Dispose()
    }
}

function Read-Backup($Path, [securestring]$Password) {
    if ([IO.FileInfo]::new($Path).Length -ne 152) { throw 'Invalid backup length' }
    $data = [IO.File]::ReadAllBytes($Path)
    if ([Text.Encoding]::ASCII.GetString($data,0,4) -cne 'GLK1') { throw 'Unsupported backup format' }
    $cipher = New-BackupCipher $Password $data[4..19]
    $plain = [byte[]]::new(104)
    try {
        $cipher.Decrypt([byte[]]$data[20..31],[byte[]]$data[48..151],[byte[]]$data[32..47],$plain,$magic)
        [Convert]::ToBase64String($plain)
    } catch [CryptographicException] {
        throw 'Incorrect password or damaged backup'
    } finally {
        [Array]::Clear($plain,0,$plain.Length)
        $cipher.Dispose()
    }
}
