#Requires -Version 7.2
$ErrorActionPreference = 'Stop'
$originalAppData = $env:LOCALAPPDATA
$originalPublic = $env:LAUNCHER_UPDATE_PUBLIC_KEY
$root = (Resolve-Path "$PSScriptRoot/..").Path
$dir = Join-Path $root "target/key-test-$([guid]::NewGuid())"
$file = "$dir/publish-key.backup"
$answers = [Collections.Generic.Queue[string]]::new()
function Read-Host($Prompt,[switch]$AsSecureString) {
    $answer = $answers.Dequeue()
    if ($AsSecureString) { return ConvertTo-SecureString $answer -AsPlainText -Force }
    $answer
}
function Assert-Rejected([scriptblock]$Action, $Message) {
    try { & $Action } catch {
        if ($_.Exception.Message -like "*$Message*") { return }
        throw
    }
    throw "Expected failure: $Message"
}
try {
    $env:LOCALAPPDATA = "$dir/source"
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = $null
    . "$PSScriptRoot/publish_common.ps1"
    $source = New-SigningKey
    Save-SigningKey $source
    $pass = [guid]::NewGuid().ToString()
    $answers.Enqueue($pass)
    $answers.Enqueue('different')
    Assert-Rejected { & "$PSScriptRoot/backup_publish_key.ps1" -Output $file } 'do not match'
    $answers.Enqueue($pass)
    $answers.Enqueue($pass)
    & "$PSScriptRoot/backup_publish_key.ps1" -Output $file
    Assert-Rejected { & "$PSScriptRoot/backup_publish_key.ps1" -Output $file } 'Destination exists'

    $env:LOCALAPPDATA = "$dir/destination"
    . "$PSScriptRoot/publish_common.ps1"
    $restore = "$PSScriptRoot/restore_publish_key.ps1"
    $answers.Enqueue('wrong password')
    Assert-Rejected { & $restore -InputFile $file } 'Incorrect password'
    $damaged = [IO.File]::ReadAllBytes($file)
    $damaged[50] = $damaged[50] -bxor 1
    [IO.File]::WriteAllBytes("$dir/bad.backup",$damaged)
    $answers.Enqueue($pass)
    Assert-Rejected { & $restore -InputFile "$dir/bad.backup" } 'damaged backup'
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = Get-PublicKey (New-SigningKey)
    $answers.Enqueue($pass)
    Assert-Rejected { & $restore -InputFile $file } 'Key differs'
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = Get-PublicKey $source
    $answers.Enqueue($pass)
    & $restore -InputFile $file -VerifyOnly
    if (Test-Path -LiteralPath $keyPath) { throw 'Unexpected key write' }
    $answers.Enqueue($pass)
    & $restore -InputFile $file
    if ((Read-SigningKey) -cne $source) { throw 'Restored key mismatch' }
    $answers.Enqueue($pass)
    $answers.Enqueue('no')
    Assert-Rejected { & $restore -InputFile $file } 'Cancelled'
    if ((Read-SigningKey) -cne $source) { throw 'Existing key damaged' }
    Write-Host 'Key backup tests passed.'
} finally {
    $env:LOCALAPPDATA = $originalAppData
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = $originalPublic
    if ((Test-Path -LiteralPath $dir) -and (Resolve-Path -LiteralPath $dir).Path.StartsWith("$root\target\key-test-")) {
        Remove-Item -LiteralPath $dir -Recurse -Force
    }
}
