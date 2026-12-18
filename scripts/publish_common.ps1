#Requires -Version 7.0
$repository = 'lijie/GameLauncher'
$keyPath = Join-Path $env:LOCALAPPDATA 'GameLauncher/publish-key.dpapi'
$versionPattern = '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-rc\.(0|[1-9][0-9]*))?$'

function Get-BumpedVersion($Version, [ValidateSet('patch','minor','major')]$Bump) {
    if ($Version -cnotmatch $versionPattern -or $Version.Contains('-')) {
        throw 'Automatic bumps require a stable version. Set RC versions manually.'
    }
    $v = [version]$Version
    switch ($Bump) {
        patch { return [version]::new($v.Major, $v.Minor, ($v.Build + 1)).ToString() }
        minor { return [version]::new($v.Major, ($v.Minor + 1), 0).ToString() }
        major { return [version]::new(($v.Major + 1), 0, 0).ToString() }
    }
}

function Assert-BumpSource($Branch, $Base) {
    $current = git symbolic-ref --quiet HEAD
    if ($LASTEXITCODE -or !$Branch -or $current -cne $Branch) { throw 'Expected the original checked-out branch' }
    $head = git rev-parse HEAD
    if ($LASTEXITCODE -or $head -ne $Base) { throw 'HEAD changed during version bump' }
    $changes = git status --porcelain --untracked-files=normal
    if ($LASTEXITCODE -or $changes) { throw 'Commit or stash changes before using -Bump' }
}

function Find-Nsh {
    $command = Get-Command nsh.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    # An existing terminal does not inherit PATH changes made by the installer.
    $candidates = @()
    if ($env:NSH_INSTALL_DIR) { $candidates += Join-Path $env:NSH_INSTALL_DIR 'bin/nsh.exe' }
    if ($env:LOCALAPPDATA) { $candidates += Join-Path (Join-Path $env:LOCALAPPDATA 'nsh') 'bin/nsh.exe' }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { return $candidate }
    }
    return $null
}

function Resolve-Nsh {
    $nsh = Find-Nsh
    if (!$nsh) { throw 'nsh not found. Install it from https://nsh.dev/docs/installation or add it to PATH.' }
    $nsh
}

function Initialize-Toolchain($Root) {
    if (!(Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
        $env:CARGO_HOME = "$Root/.local/cargo"
        $env:RUSTUP_HOME = "$Root/.local/rustup"
        $env:Path = "$env:CARGO_HOME/bin;$env:Path"
    }
    $nsh = Resolve-Nsh
    $nshDirectory = Split-Path -Parent $nsh
    if (($env:Path -split ';') -notcontains $nshDirectory) { $env:Path = "$nshDirectory;$env:Path" }
    foreach ($tool in 'git.exe','cargo.exe','rustc.exe','nsh.exe') {
        Get-Command $tool -ErrorAction Stop | Out-Null
    }
}

function Find-GitHubCli {
    if (Get-Command gh.exe -CommandType Application -ErrorAction SilentlyContinue) { return $true }
    # An existing terminal does not inherit PATH changes made by the MSI.
    $directories = @(
        "$env:ProgramFiles\GitHub CLI"
        "$env:LOCALAPPDATA\Microsoft\WinGet\Links"
        [Environment]::GetEnvironmentVariable('Path','Machine') -split ';'
        [Environment]::GetEnvironmentVariable('Path','User') -split ';'
    )
    foreach ($directory in $directories) {
        if ($directory -and [IO.Path]::IsPathFullyQualified($directory) -and [IO.File]::Exists("$directory\gh.exe")) {
            $env:Path += ";$directory"
            return $true
        }
    }
    return $false
}

function Initialize-GitHubCli([switch]$Install) {
    if (!(Find-GitHubCli)) {
        if (!$Install) { throw 'GitHub CLI not found. Run scripts/setup_publish.ps1 first.' }
        winget.exe install --id GitHub.cli --exact --source winget
        $code = $LASTEXITCODE
        if (!(Find-GitHubCli)) { throw "Cannot locate gh.exe after winget (exit $code). Check the GitHub CLI installation." }
    }
    gh.exe --version | Out-Null
    if ($LASTEXITCODE) { throw 'Found gh.exe but gh --version failed.' }
}

function Get-PublicKey($Private) {
    $key = [Security.Cryptography.CngKey]::Import([Convert]::FromBase64String($Private), [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
    try {
        if ($key.Algorithm.Algorithm -ne 'ECDSA_P256') { throw 'Expected ECDSA P-256' }
        [Convert]::ToBase64String($key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    } finally { $key.Dispose() }
}

function New-SigningKey {
    $key = [Security.Cryptography.ECDsaCng]::new(256)
    try { [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)) }
    finally { $key.Dispose() }
}

function Read-SigningKey($Path = $keyPath) {
    $secure = Get-Content -Raw -LiteralPath $Path | ConvertTo-SecureString -ErrorAction Stop
    [Net.NetworkCredential]::new('', $secure).Password
}

function Save-SigningKey($Private) {
    $public = Get-PublicKey $Private
    if ($env:LAUNCHER_UPDATE_PUBLIC_KEY -and $public -cne $env:LAUNCHER_UPDATE_PUBLIC_KEY) {
        throw 'Key differs from LAUNCHER_UPDATE_PUBLIC_KEY'
    }
    $replace = Test-Path -LiteralPath $keyPath
    if ($replace) {
        if ((Read-Host 'Replacing the saved key may break client updates. Type REPLACE') -cne 'REPLACE') { throw 'Cancelled' }
    }
    $encrypted = ConvertTo-SecureString $Private -AsPlainText -Force | ConvertFrom-SecureString
    [IO.Directory]::CreateDirectory((Split-Path $keyPath)) | Out-Null
    $tmp = "$keyPath.$([guid]::NewGuid())"
    try {
        [IO.File]::WriteAllText($tmp, $encrypted)
        if ((Read-SigningKey $tmp) -cne $Private) { throw 'Key storage verification failed' }
        [IO.File]::Move($tmp,$keyPath,$replace)
    } finally { [IO.File]::Delete($tmp) }
}
