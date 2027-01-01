# Install and test the exact NSIS artifact ONLY on a disposable GitHub-hosted runner.
param(
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][string]$ExpectedVersion,
    [Parameter(Mandatory=$true)][string]$PreviousInstaller
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'This destructive installer smoke test is restricted to a GitHub-hosted runner.'
}
$Installer = (Resolve-Path -LiteralPath $Installer).Path
if ([IO.Path]::GetFileName($Installer) -ne "Pirate-Cinema-Setup-$ExpectedVersion-win-x64.exe") { throw 'Incorrect package name' }
$provenance = Get-Content -LiteralPath (Join-Path (Split-Path $Installer) 'provenance.json') -Raw | ConvertFrom-Json
if ($provenance.name -ne [IO.Path]::GetFileName($Installer) -or $provenance.source -ne $env:GITHUB_SHA -or (Get-FileHash -LiteralPath $Installer).Hash -ne $provenance.sha256) { throw 'Installer provenance mismatch' }
# A pinned, published stable artifact is the input to the upgrade, never a rebuild.
$PreviousInstaller = (Resolve-Path -LiteralPath $PreviousInstaller).Path
if ([IO.Path]::GetFileName($PreviousInstaller) -ne 'Pirate-Cinema-Setup-1.0.4-win-x64.exe' -or
    (Get-Item -LiteralPath $PreviousInstaller).Length -ne 56517160 -or
    (Get-FileHash -LiteralPath $PreviousInstaller).Hash -ne 'AE3AB5FC56EF1AEAAEA116F9A7C2C7E3884C12D4E9E078447D1B252582E37F1B') {
    throw 'Published v1.0.4 installer identity mismatch'
}
$registry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PirateCinema'
if (Test-Path $registry) { throw 'Runner has an existing installation; refusing to overwrite it' }
if (Get-Process pirate-cinema -ErrorAction SilentlyContinue) { throw 'Runner has an existing Pirate Cinema process' }
$root = Join-Path $env:RUNNER_TEMP ('pirate-cinema-package-smoke-' + [guid]::NewGuid().ToString('N'))
$install = Join-Path $root 'install'
$exe = Join-Path $install 'pirate-cinema.exe'
$ffmpeg = Join-Path $install 'ffmpeg\ffmpeg.exe'
$seedScript = Join-Path $PSScriptRoot 'smoke_owned_fixture.py'
$upgradeScript = Join-Path $PSScriptRoot 'smoke_upgrade_profile.py'
$python = (Get-Command python -ErrorAction Stop).Source
$fixture = Join-Path $root 'owned-fixture.mp4'
$seed = $null
$genreSeed = $null
$process = $null
New-Item -ItemType Directory -Path $root -Force | Out-Null

function Install-Package([string]$path, [string]$version, [switch]$Upgrade) {
    # /D must be the final NSIS argument. The upgrade deliberately does not pass
    # it: the candidate has to discover the existing non-default install path.
    $arguments = if ($Upgrade) { @('/S') } else { @('/S', "/D=$install") }
    $installerProcess = Start-Process -FilePath $path -ArgumentList $arguments -Wait -PassThru
    if ($installerProcess.ExitCode -ne 0) { throw "Installer exit $($installerProcess.ExitCode)" }
    $entry = Get-ItemProperty -LiteralPath $registry
    if ($entry.DisplayVersion -ne $version -or [IO.Path]::GetFullPath($entry.InstallLocation) -ne [IO.Path]::GetFullPath($install)) {
        throw 'Incorrect installed version or path'
    }
    foreach ($file in @($exe, $ffmpeg, (Join-Path $install 'Uninstall Pirate Cinema.exe'))) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing installed file: $file" }
    }
}

function New-OwnedFixture {
    # Verify each installed FFmpeg with owned synthetic H.264/AAC, seek and both streams.
    & $ffmpeg -hide_banner -loglevel error -xerror -f lavfi -i 'testsrc2=size=320x180:rate=24' -f lavfi -i 'sine=frequency=440:sample_rate=44100' -t 40 -c:v libx264 -preset ultrafast -g 48 -pix_fmt yuv420p -c:a aac -movflags +faststart -y $fixture
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $fixture)) { throw 'Installed FFmpeg cannot create test fixture' }
    & $ffmpeg -hide_banner -loglevel error -xerror -ss 1 -i $fixture -map '0:v:0' -map '0:a:0' -f null NUL
    if ($LASTEXITCODE -ne 0) { throw 'Installed FFmpeg cannot decode both fixture streams after seek' }
}

function Start-OwnedProfile([string]$path, [string]$label, [string]$settings) {
    New-Item -ItemType Directory -Path $path -Force | Out-Null
    $env:PIRATE_CINEMA_DATA_DIR = $path
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root "webview2-$label"
    $env:PIRATE_CINEMA_SMOKE_TRACE = Join-Path $root "lifecycle-$label.log"
    [IO.File]::WriteAllText($env:PIRATE_CINEMA_SMOKE_TRACE, '')
    [IO.File]::WriteAllText((Join-Path $path 'settings.json'), $settings)
    $script:seedLog = Join-Path $root "seed-$label.log"
    $script:seedErr = Join-Path $root "seed-$label.err"
    $script:seed = Start-Process -FilePath $python -ArgumentList @('-u', ('"' + $seedScript + '"'), 'serve', ('"' + $fixture + '"'), ('"' + $path + '"')) -WindowStyle Hidden -RedirectStandardOutput $seedLog -RedirectStandardError $seedErr -PassThru
    $deadline = (Get-Date).AddSeconds(15)
    while (-not (Test-Path -LiteralPath (Join-Path $path 'owned-fixture.ready'))) {
        $seed.Refresh()
        if ($seed.HasExited -or (Get-Date) -ge $deadline) { throw 'Owned fixture seeder failed to start' }
        Start-Sleep -Milliseconds 250
    }
}

function Stop-OwnedSeeder {
    if ($seed) {
        if (-not $seed.HasExited) { Stop-Process -Id $seed.Id -Force -ErrorAction SilentlyContinue; $seed.WaitForExit() }
        Get-Content -LiteralPath $seedLog -ErrorAction SilentlyContinue
        Get-Content -LiteralPath $seedErr -ErrorAction SilentlyContinue
        $script:seed = $null
    }
}

function Initialize-StableProfile([string]$path) {
    # The published stable app has no hosted instrumentation. Wait for its
    # native window and for SQLite schema initialization, then close normally.
    # Exercise stable's real portable-data fallback, not the test-only override.
    Remove-Item -LiteralPath 'Env:\PIRATE_CINEMA_DATA_DIR'
    try {
        $script:process = Start-Process -FilePath $exe -WorkingDirectory $install -PassThru
    } finally {
        $env:PIRATE_CINEMA_DATA_DIR = $path
    }
    $deadline = (Get-Date).AddSeconds(60)
    $ready = $false
    do {
        Start-Sleep -Milliseconds 500
        $process.Refresh()
        if ($process.HasExited) { throw "Stable application exited early: $($process.ExitCode)" }
        if ($process.MainWindowHandle -ne 0) {
            & $python -B -c 'import pathlib,sqlite3,sys; p=pathlib.Path(sys.argv[1]); db=sqlite3.connect(p.resolve().as_uri()+"?mode=ro",uri=True); db.execute("SELECT file_index,playback_timecode FROM media_file_history LIMIT 0"); db.close()' (Join-Path $path 'history.sqlite') 2>$null
            $ready = $LASTEXITCODE -eq 0
        }
    } until ($ready -or (Get-Date) -ge $deadline)
    if (-not $ready) { throw 'Stable window or actual history schema did not initialize' }
    # Allow the old WebView to render before invoking its uninstrumented close hook.
    Start-Sleep -Seconds 4
    $process.Refresh()
    if ($process.HasExited -or -not $process.CloseMainWindow() -or -not $process.WaitForExit(20000) -or $process.ExitCode -ne 0) {
        throw 'Published stable application did not close normally'
    }
}

function Invoke-PlaybackSmoke([string]$mode, [int]$resumePosition) {
    $env:PIRATE_CINEMA_SMOKE_PLAYBACK = $mode
    if ($mode -eq 'resume') { $env:PIRATE_CINEMA_SMOKE_RESUME = [string]$resumePosition } else { Remove-Item -LiteralPath 'Env:\PIRATE_CINEMA_SMOKE_RESUME' -ErrorAction SilentlyContinue }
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
function Invoke-GenreSmoke {
    # Separate clean profile and verified exact candidate binary. No media or
    # real external genre endpoints are used; only the fixed loopback fixture.
    $genreProfile = Join-Path $root 'genre-profile'
    New-Item -ItemType Directory -Path $genreProfile -ErrorAction Stop | Out-Null
    $env:PIRATE_CINEMA_DATA_DIR = $genreProfile
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $root 'webview2-genres'
    $env:PIRATE_CINEMA_SMOKE_TRACE = Join-Path $root 'lifecycle-genres.log'
    [IO.File]::WriteAllText($env:PIRATE_CINEMA_SMOKE_TRACE, '')
    [IO.File]::WriteAllText((Join-Path $genreProfile 'settings.json'), '{"onboarding_complete":true,"close_to_tray":false,"language":"en","cover_mode":"generated"}')
    Remove-Item -LiteralPath 'Env:\PIRATE_CINEMA_SMOKE_PLAYBACK' -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath 'Env:\PIRATE_CINEMA_SMOKE_RESUME' -ErrorAction SilentlyContinue
    $fixtureScript = Join-Path $PSScriptRoot 'smoke_genre_fixture.py'
    $script:genreSeed = Start-Process -FilePath $python -ArgumentList @('-u', ('"' + $fixtureScript + '"'), 'serve', ('"' + $genreProfile + '"')) -WindowStyle Hidden -PassThru
    $portFile = Join-Path $genreProfile 'genre-fixture.port'
    $deadline = (Get-Date).AddSeconds(15)
    while (-not (Test-Path -LiteralPath $portFile)) {
        $genreSeed.Refresh()
        if ($genreSeed.HasExited -or (Get-Date) -ge $deadline) { throw 'Genre fixture failed to start' }
        Start-Sleep -Milliseconds 250
    }
    $env:PIRATE_CINEMA_SMOKE_GENRES_PORT = (Get-Content -LiteralPath $portFile -Raw).Trim()
    $env:PIRATE_CINEMA_SMOKE_GENRES = '1'
    $script:process = Start-Process -FilePath $exe -WorkingDirectory $install -PassThru
    $deadline = (Get-Date).AddSeconds(130)
    do {
        Start-Sleep -Milliseconds 500
        $process.Refresh()
        if ($process.HasExited) { throw 'Genre GUI exited early' }
        $markers = Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
        if ($markers -match '^genres_failed_') { throw "Genre GUI failed: $($markers -match '^genres_failed_')" }
    } until (($markers -contains 'genres_passed') -or (Get-Date) -ge $deadline)
    foreach ($marker in @('ui_ready','genres_home_visible','genres_stale_preview','genres_defaults_loaded','genres_movie_loaded','genres_series_loaded','genres_titles_localized','genres_popular_titles_localized','genres_scroll_verified','genres_switch_verified','genres_return_verified','genres_passed')) {
        if ($markers -notcontains $marker) { throw "Missing genre marker: $marker" }
    }
    if ($process.MainWindowHandle -eq 0 -or -not $process.CloseMainWindow() -or -not $process.WaitForExit(20000) -or $process.ExitCode -ne 0) { throw 'Genre GUI did not close normally' }
    $markers = Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
    foreach ($marker in @('close_requested','progress_flushed','shutdown_worker_finished','close_enqueued')) {
        if ($markers -notcontains $marker) { throw "Missing genre lifecycle marker: $marker" }
    }
    Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
    & $python -B $fixtureScript verify $genreProfile
    if ($LASTEXITCODE -ne 0) { throw 'Unexpected genre network/cache behavior' }
    & $python -B $fixtureScript verify-titles $genreProfile
    if ($LASTEXITCODE -ne 0) { throw 'Unexpected Russian title lookup/cache behavior' }
    Write-Output 'PASS: exact installed GUI genres default, Sci-Fi, Reality-TV, horizontal scroll, stale rejection, home return and normal close.'
}

try {
    Install-Package $PreviousInstaller '1.0.4'
    $stableExeHash = (Get-FileHash -LiteralPath $exe).Hash
    New-OwnedFixture
    # Test the supported portable-data path under the real install directory;
    # a recursive cleanup or lost upgrade location now fails the assertions.
    $upgradeProfile = Join-Path $install 'portable-data'
    Start-OwnedProfile $upgradeProfile 'upgrade' '{"onboarding_complete":true,"close_to_tray":false,"language":"en","cover_mode":"generated","buffer_limit_mib":256}'
    Initialize-StableProfile $upgradeProfile
    $snapshot = Join-Path $root 'upgrade-expected.json'
    & $python -B $upgradeScript prepare $upgradeProfile $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'Could not seed the stable-initialized database' }
    Install-Package $Installer $ExpectedVersion -Upgrade
    if ((Get-FileHash -LiteralPath $exe).Hash -eq $stableExeHash) { throw 'Candidate did not replace stable binary' }
    $saved = & $python -B $upgradeScript installed $upgradeProfile $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'Candidate installer changed the existing profile' }
    Invoke-PlaybackSmoke 'resume' ([int]$saved)
    & $python -B $upgradeScript resumed $upgradeProfile $snapshot
    if ($LASTEXITCODE -ne 0) { throw 'Candidate lost old profile data after actual Resume' }
    Write-Output 'PASS: published v1.0.4 upgraded in-place; actual playback resumed at old saved position; settings, library, metadata and favorite retained.'
    Stop-OwnedSeeder

    # Preserve the existing fresh-profile decode/backward-seek/restart gate.
    New-OwnedFixture
    $profile = Join-Path $root 'profile'
    Start-OwnedProfile $profile 'fresh' '{"onboarding_complete":true,"close_to_tray":false,"language":"en"}'
    Invoke-PlaybackSmoke 'initial' 0
    $saved = & $python -B $seedScript verify $profile
    if ($LASTEXITCODE -ne 0) { throw 'Initial playback history check failed' }
    Invoke-PlaybackSmoke 'resume' ([int]$saved)
    & $python -B $seedScript verify $profile resume
    if ($LASTEXITCODE -ne 0) { throw 'Resumed playback history check failed' }
    Stop-OwnedSeeder
    Invoke-GenreSmoke
} finally {
    Write-Output '--- application lifecycle ---'
    if ($env:PIRATE_CINEMA_SMOKE_TRACE -and (Test-Path -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE)) {
        Get-Content -LiteralPath $env:PIRATE_CINEMA_SMOKE_TRACE
    }
    if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue }
    Stop-OwnedSeeder
    if ($genreSeed -and -not $genreSeed.HasExited) { Stop-Process -Id $genreSeed.Id -Force -ErrorAction SilentlyContinue }
    foreach ($name in @('PIRATE_CINEMA_DATA_DIR','WEBVIEW2_USER_DATA_FOLDER','PIRATE_CINEMA_SMOKE_TRACE','PIRATE_CINEMA_SMOKE_PLAYBACK','PIRATE_CINEMA_SMOKE_RESUME','PIRATE_CINEMA_SMOKE_GENRES','PIRATE_CINEMA_SMOKE_GENRES_PORT')) {
        Remove-Item -LiteralPath "Env:\$name" -ErrorAction SilentlyContinue
    }
}
Write-Output 'PASS: accepted NSIS EXE installed; bundled FFmpeg; actual owned media playback, backward seek, persisted resume and normal close.'
