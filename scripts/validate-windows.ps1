#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $GameExe,
    [Parameter(Mandatory)] [string] $GameTitle,
    [ValidateRange(5, 60)] [int] $SampleSeconds = 30,
    [switch] $StartupOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $root 'target/release'
$cli = Join-Path $bin 'game-launcher.exe'
$desktop = Join-Path $bin 'game-launcher-desktop.exe'
$GameExe = (Resolve-Path -LiteralPath $GameExe).Path
if (!(Test-Path -LiteralPath $cli) -or !(Test-Path -LiteralPath $desktop)) {
    throw 'Build both release executables before measuring.'
}
if (!$StartupOnly -and (Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($GameExe)) -ErrorAction SilentlyContinue)) {
    throw 'The selected game is already running. Close it before measuring.'
}

$directory = Join-Path $root ('.local/validation/' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $directory -Force | Out-Null
Write-Host "Validation data is in $directory"

function Invoke-Launcher {
    $output = & $cli @args
    if ($LASTEXITCODE -ne 0) { throw "Launcher command failed: $args" }
    ConvertFrom-Json -InputObject ($output -join "`n")
}

function Wait-For($TimeoutSeconds, [scriptblock] $Probe, [string] $Description) {
    $elapsed = [Diagnostics.Stopwatch]::StartNew()
    do {
        $value = & $Probe
        if ($value) { return $value }
        Start-Sleep -Milliseconds 10
    } while ($elapsed.Elapsed.TotalSeconds -lt $TimeoutSeconds)
    throw "Timed out waiting for $Description"
}

function Write-Cover([int] $Number, [string] $Destination) {
    $random = [Random]::new($Number)
    $bitmap = [Drawing.Bitmap]::new(480, 720)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $background = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(0, 0, 480, 720),
        [Drawing.Color]::FromArgb($random.Next(30, 190), $random.Next(30, 190), $random.Next(30, 190)),
        [Drawing.Color]::FromArgb(18, 23, 45),
        [single] 65
    )
    $font = [Drawing.Font]::new('Segoe UI', 54, [Drawing.FontStyle]::Bold)
    $accent = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(85, 223, 237, 255))
    try {
        $graphics.FillRectangle($background, 0, 0, 480, 720)
        for ($shape = 0; $shape -lt 28; $shape++) {
            $graphics.FillEllipse($accent, $random.Next(-120, 470), $random.Next(0, 540),
                $random.Next(25, 320), $random.Next(12, 150))
        }
        $graphics.DrawString(('{0:000}' -f $Number), $font, [Drawing.Brushes]::White, 30, 580)
        $bitmap.Save($Destination, [Drawing.Imaging.ImageFormat]::Jpeg)
    } finally {
        $accent.Dispose()
        $font.Dispose()
        $background.Dispose()
        $graphics.Dispose()
        $bitmap.Dispose()
    }
}

function Close-Window([Diagnostics.Process] $Process, [string] $Description) {
    $Process.Refresh()
    if ($Process.HasExited) { throw "$Description exited before its window could be closed." }
    if (!$Process.CloseMainWindow() -or !$Process.WaitForExit(15000)) {
        throw "$Description did not close after WM_CLOSE."
    }
}

function Wait-GameWindow([Diagnostics.Process] $Game) {
    Wait-For 25 {
        $Game.Refresh()
        if ($Game.HasExited) { throw 'The selected executable exited before displaying its game window.' }
        if ($Game.MainWindowHandle -ne [IntPtr]::Zero -and $Game.MainWindowTitle) {
            return $Game.MainWindowTitle
        }
    } 'the real game window'
}

function Find-LauncherButton([Diagnostics.Process] $Process, [string] $Title) {
    $element = [Windows.Automation.AutomationElement]::FromHandle($Process.MainWindowHandle)
    $name = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::NameProperty, $Title
    )
    $button = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,
        [Windows.Automation.ControlType]::Button
    )
    Wait-For 10 {
        $element.FindFirst([Windows.Automation.TreeScope]::Descendants,
            [Windows.Automation.AndCondition]::new($name, $button))
    } "the launcher button '$Title' exposed to Windows UI Automation"
}

function Confirm-Session($GameId, $Active, [Diagnostics.Process] $Worker) {
    if (!$Worker.WaitForExit(15000)) { throw 'The timing worker stayed alive after the game exited.' }
    if ($Worker.ExitCode -ne 0) { throw "The timing worker exited with code $($Worker.ExitCode)." }
    $record = @(Invoke-Launcher sessions $GameId).Where({ $_.id -eq $Active.id })[0]
    if (!$record.ended_unix_ms -or $record.duration_ms -le 0 -or $record.exit_code -ne 0) {
        throw 'The completed play session is missing or invalid.'
    }
    return $record
}

Add-Type -AssemblyName System.Drawing.Common, UIAutomationClient, UIAutomationTypes
$desktopStart = [Diagnostics.ProcessStartInfo]::new($desktop)
$gui = $null
$cliGame = $null
$game = $null
$envNames = 'GAME_LAUNCHER_DATA_DIR', 'GAME_LAUNCHER_READY_FILE', 'WEBVIEW2_USER_DATA_FOLDER'
$previousEnv = @{}
foreach ($name in $envNames) { $previousEnv[$name] = [Environment]::GetEnvironmentVariable($name) }
try {
    $env:GAME_LAUNCHER_DATA_DIR = $directory
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $directory 'webview'
    Invoke-Launcher drive configure | Out-Null
    $cover = Join-Path $directory 'fixture.jpg'
    $coverSize = 0L
    for ($i = 1; $i -le 200; $i++) {
        Write-Cover $i $cover
        $coverSize += (Get-Item -LiteralPath $cover).Length
        if ($i -eq 200) {
            $gameEntry = Invoke-Launcher add $GameTitle $GameExe --cover $cover
        } else {
            Invoke-Launcher add ('原型游戏 {0:000}' -f $i) (Join-Path $directory 'fixture.exe') --cover $cover | Out-Null
        }
    }

    $startup = @(for ($run = 1; $run -le 5; $run++) {
        $marker = Join-Path $directory "ready-$run.json"
        $env:GAME_LAUNCHER_READY_FILE = $marker
        $elapsed = [Diagnostics.Stopwatch]::StartNew()
        $gui = [Diagnostics.Process]::Start($desktopStart)
        $ready = Wait-For 25 {
            if ($gui.HasExited) { throw "The GUI exited with code $($gui.ExitCode)." }
            if (Test-Path -LiteralPath $marker) {
                try { Get-Content -LiteralPath $marker -Raw | ConvertFrom-Json } catch { }
            }
        } 'the GUI readiness marker'
        $observed = $elapsed.Elapsed.TotalMilliseconds
        if ($ready.entries -ne 200 -or $ready.covered_entries -ne 200 -or $ready.visible_covers -eq 0 -or $ready.visible_covers -ne $ready.decoded_covers) {
            throw 'The GUI did not expose 200 entries with decoded covers in the first viewport.'
        }
        if ($ready.cover_requests -gt $ready.visible_covers) {
            throw "Requested $($ready.cover_requests) covers before readiness for $($ready.visible_covers) visible cards."
        }
        $card = Find-LauncherButton $gui $GameTitle
        if (!$card.Current.IsEnabled) { throw 'The game card is disabled.' }
        $play = Find-LauncherButton $gui 'PlayGame'
        if (!$play.Current.IsEnabled) { throw 'The PlayGame button is disabled.' }
        Close-Window $gui 'The GUI'
        [pscustomobject]@{ run = $run; observed_ms = [Math]::Round($observed, 1); ready = $ready }
    })
    $startup | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $directory 'startup.json')
    Write-Host 'Finished five GUI startup runs.'
    if ($StartupOnly) {
        $startup | ConvertTo-Json -Depth 6
        return
    }

    $elapsed = [Diagnostics.Stopwatch]::StartNew()
    $receipt = Invoke-Launcher launch $gameEntry.id
    $cliMs = $elapsed.Elapsed.TotalMilliseconds
    $cliGame = Get-Process -Id $receipt.game_pid
    $cliWorker = Get-Process -Id $receipt.worker_pid
    $null = $cliWorker.Handle
    $cliActive = @(Invoke-Launcher sessions $gameEntry.id)[0]
    if ($cliActive.id -ne $receipt.session_id -or $cliActive.ended_unix_ms) {
        throw 'The CLI returned without a live play session.'
    }
    $cliWindow = Wait-GameWindow $cliGame
    Close-Window $cliGame 'The CLI-launched game'
    $cliSession = Confirm-Session $gameEntry.id $cliActive $cliWorker
    Write-Host 'Verified the real game launched and completed from the CLI with the GUI closed.'

    $env:GAME_LAUNCHER_READY_FILE = Join-Path $directory 'ready-interaction.json'
    $gui = [Diagnostics.Process]::Start($desktopStart)
    $null = Wait-For 25 { Test-Path -LiteralPath $env:GAME_LAUNCHER_READY_FILE } 'the interactive GUI'
    $play = Find-LauncherButton $gui 'PlayGame'
    $play.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()

    $active = Wait-For 15 {
        $latest = @(Invoke-Launcher sessions $gameEntry.id)[0]
        if ($latest.id -ne $cliActive.id -and !$latest.ended_unix_ms) { $latest }
    } 'the GUI-launched play session'
    $game = Get-Process -Id $active.game_pid
    $worker = Get-Process -Id $active.worker_pid
    $null = $worker.Handle
    $window = Wait-GameWindow $game
    Close-Window $gui 'The GUI during play'

    $worker.Refresh()
    $cpuStart = $worker.TotalProcessorTime
    $sampling = [Diagnostics.Stopwatch]::StartNew()
    $memory = @(for ($second = 0; $second -le $SampleSeconds; $second++) {
        $worker.Refresh()
        if ($worker.HasExited -or $game.HasExited) { throw 'A process exited during resource sampling.' }
        [pscustomobject]@{ working_set = $worker.WorkingSet64; private_bytes = $worker.PrivateMemorySize64 }
        if ($second -lt $SampleSeconds) { Start-Sleep -Seconds 1 }
    })
    $cpuMs = ($worker.TotalProcessorTime - $cpuStart).TotalMilliseconds
    $sampleMs = $sampling.Elapsed.TotalMilliseconds
    Close-Window $game 'The GUI-launched game'
    $session = Confirm-Session $gameEntry.id $active $worker
    if ($session.duration_ms + 50 -lt $sampleMs) {
        throw 'The saved play session did not cover the post-GUI sampling interval.'
    }

    $report = [ordered]@{
        windows = [Environment]::OSVersion.VersionString
        architecture = [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
        logical_processors = [Environment]::ProcessorCount
        cover_dimensions = '480 × 720'
        cover_bytes = $coverSize
        startup = $startup
        cli_return_ms = [Math]::Round($cliMs, 1)
        cli_window = $cliWindow
        cli_session = $cliSession
        gui_window = $window
        gui_session = $session
        sample_ms = $sampleMs
        worker_cpu_ms = $cpuMs
        worker_cpu_pct_one_core = [Math]::Round(100 * $cpuMs / $sampleMs, 4)
        working_set_bytes = $memory.working_set | Measure-Object -Minimum -Maximum | Select-Object Minimum, Maximum
        private_bytes = $memory.private_bytes | Measure-Object -Minimum -Maximum | Select-Object Minimum, Maximum
    }
    $report | ConvertTo-Json -Depth 6 | Tee-Object -FilePath (Join-Path $directory 'report.json')
} finally {
    foreach ($process in $gui, $cliGame, $game) {
        if ($process -and !$process.HasExited) { $null = $process.CloseMainWindow() }
    }
    foreach ($name in $envNames) { [Environment]::SetEnvironmentVariable($name, $previousEnv[$name]) }
}
