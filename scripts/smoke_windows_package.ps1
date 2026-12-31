# Install and test the exact NSIS artifact ONLY on a disposable GitHub-hosted runner.
param(
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][string]$ExpectedVersion
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'This destructive installer smoke test is restricted to a GitHub-hosted runner.'
}
$Installer = (Resolve-Path -LiteralPath $Installer).Path
if ([IO.Path]::GetFileName($Installer) -ne "Pirate-Cinema-Setup-$ExpectedVersion-win-x64.exe") { throw 'Incorrect package name' }
$provenance = Get-Content -LiteralPath (Join-Path (Split-Path $Installer) 'provenance.json') -Raw | ConvertFrom-Json
if ($provenance.name -ne [IO.Path]::GetFileName($Installer) -or $provenance.source -ne $env:GITHUB_SHA -or (Get-FileHash -LiteralPath $Installer).Hash -ne $provenance.sha256) { throw 'Installer provenance mismatch' }
$registry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema'
if (Test-Path $registry) { throw 'Runner has an existing installation; refusing to overwrite it' }
if (Get-Process pirate-cinema -ErrorAction SilentlyContinue) { throw 'Runner has an existing Pirate Cinema process' }
$root = Join-Path $env:RUNNER_TEMP ('pirate-cinema-package-smoke-' + [guid]::NewGuid().ToString('N'))
$install = Join-Path $root 'install'
$profile = Join-Path $root 'profile'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
# NSIS /D must be the final argument; this generated runner path cannot contain quotes.
$installerProcess = Start-Process -FilePath $Installer -ArgumentList @('/S', "/D=$install") -Wait -PassThru
if ($installerProcess.ExitCode -ne 0) { throw "Installer exit $($installerProcess.ExitCode)" }
$entry = Get-ItemProperty -LiteralPath $registry
if ($entry.DisplayVersion -ne $ExpectedVersion -or [IO.Path]::GetFullPath($entry.InstallLocation) -ne [IO.Path]::GetFullPath($install)) { throw 'Incorrect installed version or path' }
$exe = Join-Path $install 'pirate-cinema.exe'
$ffmpeg = Join-Path $install 'ffmpeg\ffmpeg.exe'
foreach ($path in @($exe, $ffmpeg, (Join-Path $install 'Uninstall Pirate Cinema.exe'))) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing installed file: $path" }
}
# Verify installed FFmpeg with a synthetic H.264/AAC video, including a seek and both streams.
$fixture = Join-Path $root 'owned-fixture.mp4'
& $ffmpeg -hide_banner -loglevel error -xerror -f lavfi -i 'testsrc2=size=320x180:rate=24' -f lavfi -i 'sine=frequency=440:sample_rate=44100' -t 40 -c:v libx264 -preset ultrafast -g 48 -pix_fmt yuv420p -c:a aac -movflags +faststart -y $fixture
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $fixture)) { throw 'Installed FFmpeg cannot create test fixture' }
& $ffmpeg -hide_banner -loglevel error -xerror -ss 1 -i $fixture -map '0:v:0' -map '0:a:0' -f null NUL
if ($LASTEXITCODE -ne 0) { throw 'Installed FFmpeg cannot decode both fixture streams after seek' }
# Use a fresh profile and disable close-to-tray so CloseMainWindow exercises clean shutdown.
$env:PIRATE_CINEMA_DATA_DIR = $profile
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root 'webview2'
$env:PIRATE_CINEMA_SMOKE_TRACE = Join-Path $root 'lifecycle.log'
[IO.File]::WriteAllText($env:PIRATE_CINEMA_SMOKE_TRACE, '')
[IO.File]::WriteAllText((Join-Path $profile 'settings.json'), '{"onboarding_complete":true,"close_to_tray":false,"language":"en"}')
$seedScript = Join-Path $PSScriptRoot 'smoke_owned_fixture.py'
$python = (Get-Command python -ErrorAction Stop).Source
$seed = Start-Process -FilePath $python -ArgumentList @('-u', ('"' + $seedScript + '"'), 'serve', ('"' + $fixture + '"'), ('"' + $profile + '"')) -WindowStyle Hidden -RedirectStandardOutput (Join-Path $root 'seed.log') -RedirectStandardError (Join-Path $root 'seed.err') -PassThru
$process = $null
function Invoke-PlaybackSmoke([string]$mode, [int]$resumePosition) {
    $env:PIRATE_CINEMA_SMOKE_PLAYBACK = $mode
    if ($mode -eq 'resume') { $env:PIRATE_CINEMA_SMOKE_RESUME = [string]$resumePosition }
    [IO.File]::WriteAllText($env:PIRATE_CINEMA_SMOKE_TRACE, '')
    $script:process = Start-Process -FilePath $exe -WorkingDirectory $install -PassThru
    $deadline = (Get-Date).AddSeconds(160)
    $ready = $false
    do {
        Start-Sleep -Milliseconds 500
        $process.Refresh()
        if ($process.HasExited) { throw "Application exited early: $($process.ExitCode)" }
        $markers = Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
        if ($markers -contains 'playback_failed') { throw "Real playback failed ($mode)" }
        $ready = $process.MainWindowHandle -ne 0 -and ($markers -contains 'ui_ready') -and ($markers -contains 'playback_paused')
    } until ($ready -or (Get-Date) -ge $deadline)
    if (-not $ready) { throw "Real playback smoke timeout ($mode)" }
    $expected = if ($mode -eq 'initial') { @('playback_started','backward_seeked','playback_resumed') } else { @('resume_verified') }
    foreach ($marker in $expected) {
        if ($markers -notcontains $marker) { throw "Missing playback marker: $marker" }
    }
    if (-not $process.CloseMainWindow()) { throw 'Window refused CloseMainWindow request' }
    if (-not $process.WaitForExit(20000)) { throw 'Application did not close normally' }
    if ($process.ExitCode -ne 0) { throw "Application exit $($process.ExitCode)" }
    $markers = Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
    foreach ($marker in @('close_requested','progress_flushed','shutdown_worker_finished','close_enqueued')) {
        if ($markers -notcontains $marker) { throw "Missing lifecycle marker: $marker" }
    }
    Write-Output "--- $mode application lifecycle ---"
    Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
}
try {
    $deadline = (Get-Date).AddSeconds(15)
    while (-not (Test-Path -LiteralPath (Join-Path $profile 'owned-fixture.ready'))) {
        $seed.Refresh()
        if ($seed.HasExited -or (Get-Date) -ge $deadline) { throw 'Owned fixture seeder failed to start' }
        Start-Sleep -Milliseconds 250
    }
    Invoke-PlaybackSmoke 'initial' 0
    $saved = & $python -B $seedScript verify $profile
    if ($LASTEXITCODE -ne 0) { throw 'Initial playback history check failed' }
    Invoke-PlaybackSmoke 'resume' ([int]$saved)
    & $python -B $seedScript verify $profile resume
    if ($LASTEXITCODE -ne 0) { throw 'Resumed playback history check failed' }
} finally {
    Write-Output '--- application lifecycle ---'
    Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
    Get-Content -LiteralPath (Join-Path $root 'seed.log') -ErrorAction SilentlyContinue
    Get-Content -LiteralPath (Join-Path $root 'seed.err') -ErrorAction SilentlyContinue
    if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
    if ($seed -and -not $seed.HasExited) { Stop-Process -Id $seed.Id -Force -ErrorAction SilentlyContinue }
    foreach ($name in @('PIRATE_CINEMA_DATA_DIR','WEBVIEW2_USER_DATA_FOLDER','PIRATE_CINEMA_SMOKE_TRACE','PIRATE_CINEMA_SMOKE_PLAYBACK','PIRATE_CINEMA_SMOKE_RESUME')) {
        Remove-Item -LiteralPath "Env:\$name" -ErrorAction SilentlyContinue
    }
}
Write-Output 'PASS: accepted NSIS EXE installed; bundled FFmpeg; actual owned media playback, backward seek, persisted resume and normal close.'
