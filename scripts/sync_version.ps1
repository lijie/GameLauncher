#Requires -Version 7.0
param([string]$Tag)
$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    if ($Tag -and $Tag -cne "v$version") { throw "Tag must be v$version" }
    $updates = @(
        @{ Path = 'desktop/nsh.json'; Pattern = '(?m)^(\s*"version":\s*")[^"]+"' }
        @{ Path = 'desktop/nsh.lock'; Pattern = '(?s)("name":\s*"desktop-native",\s*"version":\s*")[^"]+"' }
        @{ Path = 'desktop/ext/desktop-native/Cargo.toml'; Pattern = '(?m)^(version = ")[^"]+"' }
    )
    foreach ($update in $updates) {
        $path = $update.Path
        $content = Get-Content -Raw -LiteralPath $path
        if ($content -cnotmatch $update.Pattern) { throw "Cannot find version in $path" }
        $content = $content -replace $update.Pattern, ('${1}' + $version + '"')
        [IO.File]::WriteAllText((Resolve-Path -LiteralPath $path), $content)
    }
    cargo tree --workspace --depth 0
    if ($LASTEXITCODE) { throw 'Cannot sync Cargo.lock' }
    Push-Location desktop/ext/desktop-native
    try {
        cargo tree --depth 0
        if ($LASTEXITCODE) { throw 'Cannot sync desktop-native Cargo.lock' }
    } finally { Pop-Location }
} finally { Pop-Location }
