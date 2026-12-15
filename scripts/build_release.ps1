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
$target = 'x86_64-pc-windows-msvc'
$targetDirectory = Join-Path $root 'target'
if (!$OutputDirectory) {
    $OutputDirectory = Join-Path $targetDirectory 'packages'
}
$OutputDirectory = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)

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

Push-Location -LiteralPath $root
try {
    if ($useLocalRust) {
        $env:CARGO_HOME = $localCargoHome
        $env:RUSTUP_HOME = $localRustupHome
        $env:Path = "$localCargoBin;$env:Path"
    }

    npm.cmd ci
    if ($LASTEXITCODE -ne 0) { throw 'npm ci failed.' }

    npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw 'The frontend build failed.' }

    $metadata = cargo.exe metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Failed to read Cargo package metadata.' }
    $version = ($metadata | ConvertFrom-Json).packages.Where({ $_.name -eq 'game-launcher' })[0].version

    # Keep the CLI independent of a separately installed Visual C++ runtime.
    $runtimeConfig = 'target.x86_64-pc-windows-msvc.rustflags = ["-C", "target-feature=+crt-static"]'
    cargo.exe build --locked --release --workspace --target $target --target-dir $targetDirectory --config $runtimeConfig
    if ($LASTEXITCODE -ne 0) { throw 'The Windows release build failed.' }
} finally {
    if ($useLocalRust) {
        $env:Path = $savedPath
        $env:CARGO_HOME = $savedCargoHome
        $env:RUSTUP_HOME = $savedRustupHome
    }
    Pop-Location
}

$binaries = Join-Path $targetDirectory "$target/release"
$files = [ordered]@{
    'game-launcher.exe' = Join-Path $binaries 'game-launcher.exe'
    'game-launcher-desktop.exe' = Join-Path $binaries 'game-launcher-desktop.exe'
    'game-launcher-updater.exe' = Join-Path $binaries 'game-launcher-updater.exe'
    'README.txt' = Join-Path $root 'docs/portable-release.txt'
    'import-local-games.md' = Join-Path $root 'docs/prompts/import-local-games.md'
}
# Every prompt template ships beside the binaries; src/update.rs FILES lists the same names.
foreach ($prompt in Get-ChildItem (Join-Path $root 'docs/prompts') -Filter '*.md') {
    $files[$prompt.Name] = $prompt.FullName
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
