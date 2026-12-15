#Requires -Version 7.0
$ErrorActionPreference='Stop'
$originalEnv = @{}
foreach ($name in "GAME_LAUNCHER_DATA_DIR","GAME_LAUNCHER_READY_FILE","LAUNCHER_UPDATE_PUBLIC_KEY","LAUNCHER_UPDATE_PRIVATE_KEY") {
    $originalEnv[$name] = [Environment]::GetEnvironmentVariable($name)
}
$root = (Resolve-Path "$PSScriptRoot/..").Path
$work = New-Item -ItemType Directory "$root/target/update-test-$([guid]::NewGuid().ToString('N'))"
$work.FullName
$env:GAME_LAUNCHER_DATA_DIR = "$work/data"
$env:GAME_LAUNCHER_READY_FILE = "$work/ready.json"
$key = [Security.Cryptography.ECDsaCng]::new(256)
$env:LAUNCHER_UPDATE_PUBLIC_KEY = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob))
$env:LAUNCHER_UPDATE_PRIVATE_KEY = [Convert]::ToBase64String($key.Key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob))
$key.Dispose()
$target = 'x86_64-pc-windows-msvc'
$build = "$root/target/update-test-build"
$bin = "$build/$target/release"
$files = @("game-launcher.exe","game-launcher-desktop.exe","game-launcher-updater.exe")
foreach ($folder in 'desktop','ui','old','new') { New-Item -ItemType Directory "$work/$folder" | Out-Null }
Copy-Item "$root/src","$root/Cargo.toml","$root/Cargo.lock" $work -Recurse
Copy-Item "$root/desktop/src","$root/desktop/icons","$root/desktop/build.rs","$root/desktop/Cargo.toml","$root/desktop/tauri.conf.json" "$work/desktop" -Recurse
Copy-Item "$root/ui/dist" "$work/ui" -Recurse
Copy-Item "$root/scripts" $work -Recurse
Push-Location $work
try {
foreach ($version in '0.1.0','0.2.0') {
    $cargo = (Get-Content -Raw Cargo.toml) -replace '(?m)^version = "[^"]+"', "version = `"$version`""
    [IO.File]::WriteAllText("$work/Cargo.toml",$cargo)
    ./scripts/sync_version.ps1 -Tag "v$version"
    cargo build --locked --workspace --release --target $target --target-dir $build --config 'target.x86_64-pc-windows-msvc.rustflags = ["-C", "target-feature=+crt-static"]'
    if ($LASTEXITCODE) {throw 'build failed'}
    $folder = if ($version -eq '0.1.0') {'old'} else {'new'}
    foreach ($file in $files) { Copy-Item "$bin/$file" $folder }
    Copy-Item "$root/docs/portable-release.txt" "$folder/README.txt"
    # Every prompt template ships in the archive, so the fixture carries the full set.
    $prompts = @(Get-ChildItem "$root/docs/prompts" -Filter '*.md')
    foreach ($prompt in $prompts) { Copy-Item $prompt.FullName $folder }
    if ($folder -eq 'old') { Add-Content "$folder/import-local-games.md" 'Old prompt fixture' }
}
$files += @('README.txt') + $prompts.Name
foreach ($case in 'tamper','rollback') {
    $env:GAME_LAUNCHER_DATA_DIR = "$work/$case-data"
    $env:GAME_LAUNCHER_READY_FILE = "$work/$case-ready.json"
    Copy-Item old $case -Recurse
    & "./$case/game-launcher.exe" add "Update fixture" "$work\$case\game-launcher.exe"
    if ($LASTEXITCODE) { throw "fixture setup failed" }
    $trial = New-Item -ItemType Directory "$work/$case/.launcher-update-test"
    Copy-Item "$case/game-launcher-updater.exe" "$trial/worker.exe"
    Copy-Item new "$case-files" -Recurse
    if ($case -eq 'rollback') {
        Copy-Item "$case-files/game-launcher.exe" "$case-files/game-launcher-desktop.exe" -Force
    }
    $archive = "$trial/GameLauncher-0.2.0-windows-x64.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory("$work/$case-files",$archive)
    ./scripts/sign_release.ps1 -Version 0.2.0 -Directory $trial.FullName
    Copy-Item $archive "$trial/download.zip"
    if ($case -eq 'tamper') { [IO.File]::AppendAllText("$trial/download.zip","bad") }
    $worker = Start-Process -FilePath "$trial/worker.exe" -ArgumentList ('"'+$work.FullName+'\'+$case+'"') -WindowStyle Hidden -PassThru
    if (!$worker.WaitForExit(80000)) { throw 'worker timeout' }
    for ($i=0; $i -lt 100 -and !(Test-Path "$case-ready.json"); $i++){Start-Sleep -Milliseconds 100}
    if (!(Test-Path "$case-ready.json")) {throw "old launcher failed to restart ($case)"}
    foreach ($file in $files) {
        if ((Get-FileHash "$case/$file").Hash -ne (Get-FileHash "old/$file").Hash) {throw "restore failed $file"}
    }
    if ((Get-Content -Raw "$case-ready.json" | ConvertFrom-Json).entries -ne 1) { throw "fixture lost" }
    $errorLog=Get-Content -Raw "$case-data/update-error.log"
    if ($case -eq 'tamper' -and $errorLog -notmatch '签名') {throw $errorLog}
    if ($case -eq 'rollback' -and (!(Test-Path "$case-data/update-blocked") -or $errorLog -notmatch 'Startup failed')) {throw $errorLog}
    "$case verified"
    Get-Process game-launcher-desktop -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$work\$case\game-launcher-desktop.exe" } | ForEach-Object { $_.CloseMainWindow() }
}
$env:GAME_LAUNCHER_DATA_DIR = "$work/data"
$env:GAME_LAUNCHER_READY_FILE = "$work/ready.json"
$stage = New-Item -ItemType Directory "$work/old/.launcher-update-smoke"
Copy-Item old/game-launcher-updater.exe "$stage/worker.exe"
$archive = "$stage/GameLauncher-0.2.0-windows-x64.zip"
[IO.Compression.ZipFile]::CreateFromDirectory("$work/new",$archive)
./scripts/sign_release.ps1 -Version 0.2.0 -Directory $stage.FullName
Copy-Item $archive "$stage/download.zip"
& ./old/game-launcher.exe add "Update fixture" "$work\old\game-launcher.exe"
if ($LASTEXITCODE) {throw 'setup failed'}
$worker = Start-Process -FilePath "$stage/worker.exe" -ArgumentList ('"'+$work.FullName+'\old"') -WindowStyle Hidden -PassThru
if (!$worker.WaitForExit(80000)) {throw 'worker timeout'}
Start-Sleep -Seconds 2
if (Test-Path data/update-error.log) {throw (Get-Content -Raw data/update-error.log)}
if (!(Test-Path ready.json)) {throw 'no UI marker'}
foreach ($file in $files) {
    if ((Get-FileHash "old/$file").Hash -ne (Get-FileHash "new/$file").Hash) {throw "mismatch $file"}
}
if ((Get-Content -Raw ready.json | ConvertFrom-Json).entries -ne 1) { throw "fixture lost" }
"Upgrade verified"
} finally {
    Get-Process game-launcher-desktop -ErrorAction SilentlyContinue | Where-Object { $_.Path -in @("$work\old\game-launcher-desktop.exe","$work\tamper\game-launcher-desktop.exe","$work\rollback\game-launcher-desktop.exe") } | ForEach-Object { $_.CloseMainWindow() }
    foreach ($name in $originalEnv.Keys) { [Environment]::SetEnvironmentVariable($name,$originalEnv[$name]) }
    Pop-Location
}
