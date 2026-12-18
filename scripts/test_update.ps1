#Requires -Version 7.0
# Builds two nsh releases in a scratch copy, then drives the updater directly with
# tampered and rollback archives and with a full old-to-new upgrade.
$ErrorActionPreference = 'Stop'
$originalEnv = @{}
foreach ($name in "GAME_LAUNCHER_DATA_DIR","LAUNCHER_UPDATE_PUBLIC_KEY","LAUNCHER_UPDATE_PRIVATE_KEY") {
    $originalEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}
$root = (Resolve-Path "$PSScriptRoot/..").Path
. "$PSScriptRoot/publish_common.ps1"
Initialize-Toolchain $root
$work = (New-Item -ItemType Directory "$root/target/update-test-$([guid]::NewGuid().ToString('N'))").FullName
$work

function Copy-Tree([string] $Source, [string] $Destination, [string[]] $Exclude) {
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    foreach ($child in Get-ChildItem -LiteralPath $Source -Force) {
        if ($child.Name -in $Exclude) { continue }
        $target = Join-Path $Destination $child.Name
        if ($child.PSIsContainer) {
            Copy-Tree $child.FullName $target $Exclude
        } else {
            Copy-Item -LiteralPath $child.FullName -Destination $target
        }
    }
}

function Get-LauncherProcess([string] $Path) {
    $expected = [IO.Path]::GetFullPath($Path)
    foreach ($process in Get-Process -ErrorAction SilentlyContinue) {
        $file = $null
        try { $file = $process.Path } catch { }
        if ($file -and [IO.Path]::GetFullPath($file) -ieq $expected) { return $process }
    }
    return $null
}

function Wait-Launcher([string] $Path, [int] $Seconds = 15) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $process = Get-LauncherProcess $Path
        if ($process) { return $process }
        Start-Sleep -Milliseconds 100
    } while ($timer.Elapsed.TotalSeconds -lt $Seconds)
    throw "Launcher did not start: $Path"
}

function Stop-WorkLaunchers([string] $Root) {
    $prefix = [IO.Path]::GetFullPath($Root) + [IO.Path]::DirectorySeparatorChar
    foreach ($process in Get-Process -ErrorAction SilentlyContinue) {
        $file = $null
        try { $file = $process.Path } catch { }
        if ($file -and [IO.Path]::GetFullPath($file).StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
            $null = $process.CloseMainWindow()
            if (!$process.WaitForExit(5000)) { $process | Stop-Process -Force }
        }
    }
}

function Close-Launcher([string] $Path) {
    $process = Get-LauncherProcess $Path
    if (!$process) { return }
    $null = $process.CloseMainWindow()
    if (!$process.WaitForExit(10000)) { $process | Stop-Process -Force }
}

try {
    foreach ($item in 'src','tests','scripts','docs','Cargo.toml','Cargo.lock') {
        Copy-Item -LiteralPath (Join-Path $root $item) -Destination $work -Recurse
    }
    Copy-Tree (Join-Path $root 'desktop') (Join-Path $work 'desktop') @('.nsh','target')
    $launcherName = "$((Get-Content -Raw "$work/desktop/nsh.json" | ConvertFrom-Json).name).exe"

    $key = [Security.Cryptography.ECDsaCng]::new(256)
    $env:LAUNCHER_UPDATE_PUBLIC_KEY = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
    $env:LAUNCHER_UPDATE_PRIVATE_KEY = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob))
    $key.Dispose()

    Push-Location $work
    try {
        foreach ($case in @{Version='0.1.0'; Folder='old'}, @{Version='0.2.0'; Folder='new'}) {
            $version = $case.Version
            $cargo = (Get-Content -Raw Cargo.toml) -replace '(?m)^version = "[^"]+"', "version = `"$version`""
            [IO.File]::WriteAllText("$work/Cargo.toml", $cargo)
            ./scripts/sync_version.ps1 -Tag "v$version"
            foreach ($file in 'desktop/nsh.json','desktop/nsh.lock','desktop/ext/desktop-native/Cargo.toml') {
                if ((Get-Content -Raw "$work/$file") -notmatch [regex]::Escape($version)) {
                    throw "sync_version did not update $file to $version"
                }
            }
            $out = "$work/release-$version"
            ./scripts/build_release.ps1 -OutputDirectory $out
            $zip = Get-Item -LiteralPath "$out/GameLauncher-$version-windows-x64.zip"
            [IO.Compression.ZipFile]::ExtractToDirectory($zip.FullName, "$work/$($case.Folder)")
            $appVersion = (Get-Content -Raw "$work/$($case.Folder)/nsh/app.json" | ConvertFrom-Json).version
            if ($appVersion -cne $version) { throw "nsh/app.json version is $appVersion, expected $version" }
        }
    } finally {
        Pop-Location
    }

    $archive = [IO.Compression.ZipFile]::OpenRead("$work/release-0.1.0/GameLauncher-0.1.0-windows-x64.zip")
    try {
        $files = @($archive.Entries | ForEach-Object FullName)
    } finally {
        $archive.Dispose()
    }
    foreach ($required in $launcherName,'game-launcher.exe','game-launcher-updater.exe','nsh/app.json','nsh/bundle.nshc','nsh/assets/src/icons/add.svg','dxcompiler.dll','README.txt','import-local-games.md') {
        if ($required -notin $files) { throw "Release ZIP is missing $required" }
    }
    $assetFiles = @(Get-ChildItem -LiteralPath "$work/old/nsh/assets" -Recurse -File | ForEach-Object {
        'nsh/' + ([IO.Path]::GetRelativePath("$work/old/nsh", $_.FullName) -replace '\\', '/')
    })
    if ($assetFiles.Count -eq 0) { throw 'Release ZIP carries no nsh/assets' }
    foreach ($asset in $assetFiles) {
        if ($asset -notin $files) { throw "Release ZIP is missing $asset" }
    }
    Add-Content -LiteralPath "$work/old/import-local-games.md" -Value 'Old prompt fixture'

    foreach ($case in 'tamper','rollback') {
        $env:GAME_LAUNCHER_DATA_DIR = "$work/$case-data"
        Copy-Item "$work/old" "$work/$case" -Recurse
        & "$work/$case/game-launcher.exe" add "Update fixture" "$work\$case\game-launcher.exe" | Out-Null
        if ($LASTEXITCODE) { throw 'fixture setup failed' }
        $trial = New-Item -ItemType Directory "$work/$case/.launcher-update-test"
        Copy-Item "$work/$case/game-launcher-updater.exe" "$trial/worker.exe"
        Copy-Item "$work/new" "$work/$case-files" -Recurse
        if ($case -eq 'rollback') {
            # A launcher that cannot start must roll the whole update back.
            Copy-Item "$work/$case-files/game-launcher.exe" "$work/$case-files/$launcherName" -Force
        }
        $package = "$trial/GameLauncher-0.2.0-windows-x64.zip"
        [IO.Compression.ZipFile]::CreateFromDirectory("$work/$case-files", $package)
        ./scripts/sign_release.ps1 -Version 0.2.0 -Directory $trial.FullName
        Copy-Item $package "$trial/download.zip"
        if ($case -eq 'tamper') { [IO.File]::AppendAllText("$trial/download.zip", "bad") }
        $worker = Start-Process -FilePath "$trial/worker.exe" -ArgumentList ('"' + $work + '\' + $case + '"') -WindowStyle Hidden -PassThru
        if (!$worker.WaitForExit(80000)) { throw 'worker timeout' }
        $launcher = Wait-Launcher "$work\$case\$launcherName"
        Close-Launcher "$work\$case\$launcherName"
        foreach ($file in $files) {
            if ((Get-FileHash "$work/$case/$file").Hash -ne (Get-FileHash "$work/old/$file").Hash) { throw "restore failed $file" }
        }
        $entries = @(& "$work/$case/game-launcher.exe" list | ConvertFrom-Json)
        if ($entries.Count -ne 1 -or $entries[0].title -ne 'Update fixture') { throw "fixture lost ($case)" }
        $errorLog = Get-Content -Raw "$work/$case-data/update-error.log"
        if ($case -eq 'tamper' -and $errorLog -notmatch '签名') { throw $errorLog }
        if ($case -eq 'rollback' -and (!(Test-Path "$work/$case-data/update-blocked") -or $errorLog -notmatch 'Startup failed')) { throw $errorLog }
        "$case verified"
    }

    # 0.5.1 shipped without nsh/assets; the next release's archive must restore the icons.
    Remove-Item -LiteralPath "$work/old/nsh/assets" -Recurse -Force
    $env:GAME_LAUNCHER_DATA_DIR = "$work/data"
    $stage = New-Item -ItemType Directory "$work/old/.launcher-update-smoke"
    Copy-Item "$work/old/game-launcher-updater.exe" "$stage/worker.exe"
    $package = "$stage/GameLauncher-0.2.0-windows-x64.zip"
    # A release may add files: the updater installs whatever the archive contains.
    New-Item -ItemType Directory "$work/new/extras" -Force | Out-Null
    Set-Content -LiteralPath "$work/new/extras/added.txt" -Value 'new file'
    [IO.Compression.ZipFile]::CreateFromDirectory("$work/new", $package)
    ./scripts/sign_release.ps1 -Version 0.2.0 -Directory $stage.FullName
    Copy-Item $package "$stage/download.zip"
    & "$work/old/game-launcher.exe" add "Update fixture" "$work\old\game-launcher.exe" | Out-Null
    if ($LASTEXITCODE) { throw 'setup failed' }
    $worker = Start-Process -FilePath "$stage/worker.exe" -ArgumentList ('"' + $work + '\old"') -WindowStyle Hidden -PassThru
    # The trial launcher removes its staging directory a few seconds after it starts, so watch
    # for `ready` while the worker runs instead of after it exits.
    $sawReady = $false
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (!$worker.HasExited -and $timer.Elapsed.TotalSeconds -lt 80) {
        if (Test-Path -LiteralPath "$stage/ready") { $sawReady = $true }
        Start-Sleep -Milliseconds 100
    }
    if (!$sawReady -and (Test-Path -LiteralPath "$stage/ready")) { $sawReady = $true }
    if (!$worker.HasExited -and !$worker.WaitForExit(1000)) { throw 'worker timeout' }
    if (!$sawReady) { throw 'the update trial did not run' }
    $launcher = Wait-Launcher "$work/old/$launcherName"
    Close-Launcher "$work/old/$launcherName"
    if (Test-Path -LiteralPath "$work/data/update-error.log") { throw (Get-Content -Raw "$work/data/update-error.log") }
    foreach ($file in $files) {
        if ((Get-FileHash "$work/old/$file").Hash -ne (Get-FileHash "$work/new/$file").Hash) { throw "mismatch $file" }
    }
    if ((Get-Content -Raw "$work/old/extras/added.txt").Trim() -ne 'new file') { throw 'extra release file was not installed' }
    if (!(Test-Path -LiteralPath "$work/old/nsh/assets/src/icons/add.svg")) { throw 'icon assets were not installed' }
    $entries = @(& "$work/new/game-launcher.exe" list | ConvertFrom-Json)
    if ($entries.Count -ne 1 -or $entries[0].title -ne 'Update fixture') { throw 'fixture lost' }
    "Upgrade verified"
} finally {
    Stop-WorkLaunchers $work
    foreach ($name in $originalEnv.Keys) { [Environment]::SetEnvironmentVariable($name, $originalEnv[$name]) }
}
