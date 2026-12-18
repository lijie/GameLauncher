#Requires -Version 7.0
[CmdletBinding()]
param(
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (!$IsWindows) {
    throw 'Build the Windows release on Windows.'
}

$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot 'publish_common.ps1')
$target = 'x86_64-pc-windows-msvc'
$targetDirectory = Join-Path $root 'target'
if (!$OutputDirectory) {
    $OutputDirectory = Join-Path $targetDirectory 'packages'
}
$OutputDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)

$nsh = Resolve-Nsh

$useLocalRust = !(Get-Command cargo.exe -ErrorAction SilentlyContinue)
if ($useLocalRust) {
    $localCargoHome = Join-Path $root '.local/cargo'
    $localRustupHome = Join-Path $root '.local/rustup'
    $localCargoBin = Join-Path $localCargoHome 'bin'
    if (!(Test-Path -LiteralPath (Join-Path $localCargoBin 'cargo.exe')) -or
        !(Test-Path -LiteralPath $localRustupHome -PathType Container)) {
        throw 'Install the Rust MSVC toolchain or add cargo.exe to PATH.'
    }
    $savedPath = $env:Path
    $savedCargoHome = $env:CARGO_HOME
    $savedRustupHome = $env:RUSTUP_HOME
}

$app = Join-Path $root 'desktop'
$nshOutput = Join-Path $targetDirectory 'nsh-package'

Push-Location -LiteralPath $root
try {
    if ($useLocalRust) {
        $env:CARGO_HOME = $localCargoHome
        $env:RUSTUP_HOME = $localRustupHome
        $env:Path = "$localCargoBin;$env:Path"
    }

    $metadata = cargo.exe metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Failed to read Cargo package metadata.' }
    $version = ($metadata | ConvertFrom-Json).packages.Where({ $_.name -eq 'game-launcher' })[0].version

    $nshManifest = Get-Content -Raw -LiteralPath (Join-Path $app 'nsh.json') | ConvertFrom-Json
    if ($nshManifest.version -cne $version) {
        throw "desktop/nsh.json version $($nshManifest.version) does not match Cargo.toml version $version. Run scripts/sync_version.ps1."
    }
    $nshLock = Get-Content -Raw -LiteralPath (Join-Path $app 'nsh.lock') | ConvertFrom-Json
    $lockedVersion = @($nshLock.packages | Where-Object { $_.name -eq 'desktop-native' })[0].version
    if ($lockedVersion -cne $version) {
        throw "desktop/nsh.lock version $lockedVersion does not match Cargo.toml version $version. Run scripts/sync_version.ps1."
    }
    $nativeManifest = Select-String -LiteralPath (Join-Path $app 'ext/desktop-native/Cargo.toml') -Pattern '(?m)^version = "([^"]+)"'
    if (!$nativeManifest -or $nativeManifest.Matches[0].Groups[1].Value -cne $version) {
        throw "desktop/ext/desktop-native/Cargo.toml version does not match Cargo.toml version $version. Run scripts/sync_version.ps1."
    }

    # Keep the CLI independent of a separately installed Visual C++ runtime.
    $runtimeConfig = 'target.x86_64-pc-windows-msvc.rustflags = ["-C", "target-feature=+crt-static"]'
    cargo.exe build --locked --release --bin game-launcher --bin game-launcher-updater --target $target --target-dir $targetDirectory --config $runtimeConfig
    if ($LASTEXITCODE -ne 0) { throw 'The Windows release build failed.' }

    if (Test-Path -LiteralPath $nshOutput) {
        Remove-Item -LiteralPath $nshOutput -Recurse -Force
    }
    & $nsh package --target windows --out $nshOutput $app
    if ($LASTEXITCODE -ne 0) { throw 'The nsh package build failed.' }
} finally {
    if ($useLocalRust) {
        $env:Path = $savedPath
        $env:CARGO_HOME = $savedCargoHome
        $env:RUSTUP_HOME = $savedRustupHome
    }
    Pop-Location
}

$binaries = Join-Path $targetDirectory "$target/release"
$package = Join-Path $nshOutput $nshManifest.name
$launcher = "$($nshManifest.name).exe"
$files = [ordered]@{
    $launcher = Join-Path $package $launcher
    'game-launcher.exe' = Join-Path $binaries 'game-launcher.exe'
    'game-launcher-updater.exe' = Join-Path $binaries 'game-launcher-updater.exe'
    'dxcompiler.dll' = Join-Path $package 'dxcompiler.dll'
    'dxcompiler.LICENSE-LLVM.txt' = Join-Path $package 'dxcompiler.LICENSE-LLVM.txt'
    'dxcompiler.LICENSE-MIT.txt' = Join-Path $package 'dxcompiler.LICENSE-MIT.txt'
    'dxcompiler.LICENSE-MS.txt' = Join-Path $package 'dxcompiler.LICENSE-MS.txt'
    'README.txt' = Join-Path $root 'docs/portable-release.txt'
}
# Ship the whole nsh folder: the runner reads app.json, bundle.nshc and nsh/assets (bundled icons, images) from disk.
$nshFolder = Join-Path $package 'nsh'
foreach ($item in Get-ChildItem -LiteralPath $nshFolder -Recurse -File) {
    $key = 'nsh/' + ([IO.Path]::GetRelativePath($nshFolder, $item.FullName) -replace '\\', '/')
    $files[$key] = $item.FullName
}
foreach ($required in 'nsh/app.json', 'nsh/bundle.nshc') {
    if (!$files.Contains($required)) {
        throw "Missing release file $required"
    }
}
# Every prompt template ships beside the binaries; the updater installs whatever the archive contains and requires only the shell, CLI and updater.
foreach ($prompt in Get-ChildItem (Join-Path $root 'docs/prompts') -Filter '*.md') {
    $files[$prompt.Name] = $prompt.FullName
}
foreach ($entry in $files.GetEnumerator()) {
    if (!(Test-Path -LiteralPath $entry.Value -PathType Leaf)) {
        throw "Missing release file $($entry.Value)"
    }
}

[IO.Directory]::CreateDirectory($OutputDirectory) | Out-Null
$zip = Join-Path $OutputDirectory "GameLauncher-$version-windows-x64.zip"
$temporaryZip = Join-Path $OutputDirectory ('.' + [Guid]::NewGuid().ToString('N') + '.zip')
try {
    $archive = [IO.Compression.ZipFile]::Open($temporaryZip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($entry in $files.GetEnumerator()) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
                $archive, $entry.Value, $entry.Key, [IO.Compression.CompressionLevel]::Optimal
            ) | Out-Null
        }
    } finally {
        $archive.Dispose()
    }
    [IO.File]::Move($temporaryZip, $zip, $true)
} finally {
    if (Test-Path -LiteralPath $temporaryZip) {
        Remove-Item -LiteralPath $temporaryZip -Force
    }
}

Get-Item -LiteralPath $zip
