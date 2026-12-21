[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Resolve-AcceptanceNsh {
    try {
        return (Get-Command nsh.exe -ErrorAction Stop).Source
    } catch {
    }
    # An existing terminal may not inherit PATH changes made by the nsh installer.
    $candidates = @()
    if ($env:NSH_INSTALL_DIR) {
        $candidates += Join-Path $env:NSH_INSTALL_DIR 'bin\nsh.exe'
    }
    if ($env:LOCALAPPDATA) {
        $candidates += Join-Path (Join-Path $env:LOCALAPPDATA 'nsh') 'bin\nsh.exe'
    }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return $candidate
        }
    }
    throw 'nsh.exe not found. Install it from https://nsh.dev/docs/installation or add it to PATH.'
}

function Test-CargoOnPath {
    try {
        Get-Command cargo.exe -ErrorAction Stop | Out-Null
        return $true
    } catch {
        return $false
    }
}

$root = Split-Path -Parent $PSScriptRoot
$targetDirectory = Join-Path $root 'target'
$app = Join-Path $root 'desktop'
$nsh = Resolve-AcceptanceNsh

$useLocalRust = -not (Test-CargoOnPath)
$savedPath = $env:Path
$savedCargoHome = $env:CARGO_HOME
$savedRustupHome = $env:RUSTUP_HOME

if ($useLocalRust) {
    $localCargoHome = Join-Path $root '.local\cargo'
    $localRustupHome = Join-Path $root '.local\rustup'
    $localCargoBin = Join-Path $localCargoHome 'bin'
    if (-not (Test-Path -LiteralPath (Join-Path $localCargoBin 'cargo.exe') -PathType Leaf) -or
        -not (Test-Path -LiteralPath $localRustupHome -PathType Container)) {
        throw 'Install the Rust MSVC toolchain or add cargo.exe to PATH.'
    }
}

try {
    if ($useLocalRust) {
        $env:CARGO_HOME = $localCargoHome
        $env:RUSTUP_HOME = $localRustupHome
        $env:Path = "$localCargoBin;$savedPath"
    }

    Push-Location -LiteralPath $root
    try {
        & cargo.exe build --locked --release --bin game-launcher --bin game-launcher-updater --target-dir $targetDirectory
        if ($LASTEXITCODE -ne 0) {
            throw "The release CLI/updater build failed (exit $LASTEXITCODE)."
        }
    } finally {
        Pop-Location
    }

    Push-Location -LiteralPath $app
    try {
        & $nsh package --target windows
        if ($LASTEXITCODE -ne 0) {
            throw "The nsh package build failed (exit $LASTEXITCODE)."
        }
    } finally {
        Pop-Location
    }
} finally {
    $env:Path = $savedPath
    if ($null -eq $savedCargoHome) {
        Remove-Item Env:CARGO_HOME -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_HOME = $savedCargoHome
    }
    if ($null -eq $savedRustupHome) {
        Remove-Item Env:RUSTUP_HOME -ErrorAction SilentlyContinue
    } else {
        $env:RUSTUP_HOME = $savedRustupHome
    }
}

$nshManifest = Get-Content -Raw -LiteralPath (Join-Path $app 'nsh.json') | ConvertFrom-Json
$appName = $nshManifest.name
$outDir = Join-Path $app (".nsh\out\" + $appName)
if (-not (Test-Path -LiteralPath $outDir -PathType Container)) {
    throw "Expected nsh package output directory not found: $outDir"
}

$releaseBinaries = Join-Path $targetDirectory 'release'
foreach ($binary in 'game-launcher.exe', 'game-launcher-updater.exe') {
    $source = Join-Path $releaseBinaries $binary
    if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Built binary not found: $source"
    }
    Copy-Item -LiteralPath $source -Destination (Join-Path $outDir $binary) -Force
}

$promptsDir = Join-Path $root 'docs\prompts'
if (Test-Path -LiteralPath $promptsDir -PathType Container) {
    foreach ($prompt in Get-ChildItem -LiteralPath $promptsDir -Filter '*.md' -File) {
        Copy-Item -LiteralPath $prompt.FullName -Destination (Join-Path $outDir $prompt.Name) -Force
    }
}

foreach ($required in "$appName.exe", 'game-launcher.exe', 'game-launcher-updater.exe') {
    $targetFile = Join-Path $outDir $required
    if (-not (Test-Path -LiteralPath $targetFile -PathType Leaf)) {
        throw "Missing acceptance binary: $targetFile"
    }
}

Get-Item -LiteralPath (Join-Path $outDir "$appName.exe")
