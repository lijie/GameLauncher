#Requires -Version 7.0
param([string]$Tag)
$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    if ($Tag -and $Tag -cne "v$version") { throw "Tag must be v$version" }
    foreach ($path in 'desktop/Cargo.toml','desktop/tauri.conf.json') {
        $content = Get-Content -Raw $path
        $content = $content -replace '(?m)^(version = "|  "version": ")[^"]+"', ('${1}' + $version + '"')
        [IO.File]::WriteAllText((Resolve-Path $path), $content)
    }
    cargo tree --workspace --depth 0
    if ($LASTEXITCODE) { throw 'Cannot sync Cargo.lock' }
} finally { Pop-Location }
