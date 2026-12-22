# Run from Git Bash on a Windows machine without an installed copy.
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{AD860892-56E4-4382-BCED-86E0A72A158D}_is1'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Ravenswatch Buddy\Ravenswatch Buddy.lnk'
$play = Join-Path (Split-Path -Parent $shortcut) 'Ravenswatch with Buddy.lnk'
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath $play)) {
    throw 'Ravenswatch Buddy is already installed'
}

$version = (cargo pkgid --locked) -replace '^.*[#@]', ''
if ($LASTEXITCODE) { throw 'Cannot determine the package version' }
$file = "ravenswatch-buddy-setup-$version-windows-x86_64.exe"
$setup = (Resolve-Path -LiteralPath "$PSScriptRoot/../target/$file").Path
$hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
if ((Get-Content -Raw -LiteralPath "$setup.sha256") -cne "$hash  $file`n") {
    throw 'Windows Setup checksum or filename mismatch'
}

$destination = Join-Path ([IO.Path]::GetTempPath()) "Buddy test $([guid]::NewGuid())"
$uninstaller = Join-Path $destination 'unins000.exe'
$options = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
try {
    $argsList = $options + (' /DIR="{0}"' -f $destination)
    $result = Start-Process $setup -ArgumentList $argsList -Wait -PassThru -WindowStyle Hidden
    if ($result.ExitCode) { throw "Windows Setup failed ($($result.ExitCode))" }
    if (!(Test-Path -LiteralPath $uninstaller)) { throw 'Missing uninstaller' }
    if (!(Test-Path -LiteralPath $shortcut)) { throw 'Missing Start menu shortcut' }
    $viewer = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    if ($viewer -ne (Join-Path $destination 'BuddyViewer.exe')) { throw 'Wrong viewer shortcut' }
    $image = [IO.File]::ReadAllBytes($viewer)
    if ([BitConverter]::ToUInt16($image, ([BitConverter]::ToInt32($image, 60) + 24 + 68)) -ne 2) {
        throw 'Installed viewer would open a console'
    }
    if ((Test-Path -LiteralPath $play) -or (Test-Path -LiteralPath "$destination/overlay")) {
        throw 'Viewer-only setup installed overlay files'
    }
    if ((Get-ItemPropertyValue -LiteralPath $key -Name DisplayVersion) -ne $version) {
        throw 'Incorrect installed version'
    }
    bash "$PSScriptRoot/package.sh" $destination
    if ($LASTEXITCODE) { throw 'Installed package tests failed' }
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        $result = Start-Process $uninstaller -ArgumentList $options -Wait -PassThru -WindowStyle Hidden
        if ($result.ExitCode) { throw "Uninstall failed ($($result.ExitCode))" }
    }
}
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $shortcut) -or
    (Test-Path -LiteralPath "$destination/ravenswatch-buddy.exe")) {
    throw 'Uninstall left the application, shortcut or uninstall entry behind'
}

# Exercise the real packaged helper and archive against a disposable CLI.
$sandbox = Join-Path ([IO.Path]::GetTempPath()) "Buddy RSMM $([guid]::NewGuid())"
$game = Join-Path $sandbox 'Game'
$profileDir = Join-Path $sandbox 'Профиль 1'
$mod = Join-Path $profileDir 'RavenswatchOverlay'
$runtime = Join-Path $game 'mods/RavenswatchOverlay'
$env:RSMM_CLI = Join-Path $sandbox 'rsmm.exe'
$env:RW_BUDDY_GAME_DIR = $game
$env:RSMM_MODS_DIR = $profileDir
$env:RW_BUDDY_HOME = Join-Path $sandbox 'Папка Buddy'
$log = Join-Path $sandbox 'setup.log'
function Invoke-BuddySetup([string]$Components, [bool]$ExpectFailure = $false) {
    $params = $options + (' /DIR="{0}" /COMPONENTS="{1}" /LOG="{2}"' -f $destination,$Components,$log)
    $run = Start-Process $setup -ArgumentList $params -Wait -PassThru -WindowStyle Hidden
    if (($run.ExitCode -ne 0) -ne $ExpectFailure) {
        Get-Content -LiteralPath $log -Tail 18
        throw "Unexpected setup result for $Components ($($run.ExitCode))"
    }
}
try {
    New-Item -ItemType Directory -Path $game,$mod | Out-Null
    New-Item -ItemType File -Path "$game/Ravenswatch.exe","$game/test-only","$game/stale" | Out-Null
    Set-Content -LiteralPath "$mod/config.toml" -Value 'preserve = true'
    $source = (Resolve-Path -LiteralPath "$PSScriptRoot/SetupManager.cs").Path
    & "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:exe /reference:System.IO.Compression.FileSystem.dll "/out:$env:RSMM_CLI" $source
    if ($LASTEXITCODE) { throw 'Cannot build test RSMM' }
    Invoke-BuddySetup overlay $true
    if (((Get-Content -LiteralPath "$game/commands") -join ',') -ne 'doctor,update-data' -or
        (Test-Path -LiteralPath "$mod/init.lua")) { throw 'Stale game modified' }
    New-Item -ItemType File -Path "$game/matching-update" | Out-Null
    New-Item -ItemType File -Path "$game/fail" | Out-Null
    Invoke-BuddySetup overlay $true
    if ((Test-Path -LiteralPath "$game/stale") -or (Test-Path -LiteralPath "$mod/init.lua") -or
        (Test-Path -LiteralPath $uninstaller)) {
        throw 'Apply failure did not roll back'
    }
    Remove-Item -LiteralPath "$game/fail"
    Invoke-BuddySetup overlay
    if ((Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath $play)) {
        throw 'Incorrect overlay-only shortcuts'
    }
    # Run the installed launcher against a temporary window and real Buddy binary.
    # The window never takes focus. The Rust window test covers drawing separately.
    $gameSource = (Resolve-Path -LiteralPath "$PSScriptRoot/SetupGame.cs").Path
    $exe = Join-Path $game 'Ravenswatch.exe'
    & "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:winexe /reference:System.Windows.Forms.dll "/out:$exe" $gameSource
    if ($LASTEXITCODE) { throw 'Cannot build test game window' }
    $launchLog = Join-Path $env:RW_BUDDY_HOME 'logs/launch.log'
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($play)
    if ($link.TargetPath -ne (Join-Path $destination 'overlay\pythonw.exe')) { throw 'Wrong play shortcut' }
    $played = Start-Process -FilePath $link.TargetPath -WorkingDirectory $link.WorkingDirectory -ArgumentList $link.Arguments -PassThru
    if (!$played.WaitForExit(165000)) {
        $played.Kill()
        if (Test-Path -LiteralPath $launchLog) { Get-Content -LiteralPath $launchLog }
        throw 'Play shortcut did not finish within the test timeout'
    }
    if ($played.ExitCode -or !(Select-String -Quiet -SimpleMatch 'HUD active' -LiteralPath $launchLog)) {
        Get-Content -LiteralPath $launchLog
        throw 'Launcher did not see fresh telemetry'
    }
    $recorded = @(& "$destination/ravenswatch-buddy.exe" desktop --check)
    if ($LASTEXITCODE -or !($recorded -match 'Merlin')) { throw 'Run was not archived on exit' }
    Set-Content -LiteralPath "$runtime/.rsmm_state" -Value 'preserve'
    Invoke-BuddySetup 'viewer,overlay'
    $after = @(& "$destination/ravenswatch-buddy.exe" desktop --check)
    if ($LASTEXITCODE -or (Compare-Object $recorded $after)) { throw 'Upgrade changed the library' }
    foreach ($path in @($shortcut,$play,"$runtime/collector.lua","$mod/init.lua",
                         "$destination/overlay/install.json","$destination/overlay/pythonw.exe")) {
        if (!(Test-Path -LiteralPath $path)) { throw "Missing $path" }
    }
    if (@(Get-Content "$game/commands" | Where-Object { $_ -eq 'install-loader' }).Count -ne 1) {
        throw 'Shared loader was not installed exactly once'
    }
    New-Item -ItemType File -Path "$game/old-loader" | Out-Null
    Invoke-BuddySetup 'viewer,overlay'
    if ((Test-Path -LiteralPath "$game/old-loader") -or
        @(Get-Content "$game/commands" | Where-Object { $_ -eq 'install-loader' }).Count -ne 2) {
        throw 'Setup did not refresh the outdated loader'
    }
    New-Item -ItemType File -Path "$game/fail" | Out-Null
    $failure = Start-Process $uninstaller -ArgumentList "$options /LOCALONLY=1" -Wait -PassThru -WindowStyle Hidden
    if (!$failure.ExitCode -or !(Test-Path -LiteralPath "$mod/init.lua") -or
        !(Test-Path -LiteralPath "$destination/overlay/install.json")) {
        throw 'Failed removal lost the managed overlay'
    }
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        Remove-Item -LiteralPath "$game/fail" -ErrorAction SilentlyContinue
        $result = Start-Process $uninstaller -ArgumentList $options -Wait -PassThru -WindowStyle Hidden
        if ($result.ExitCode) { throw "Overlay uninstall failed ($($result.ExitCode))" }
    }
}
foreach ($path in @($shortcut,$play,$key,"$mod/init.lua","$runtime/collector.lua","$destination/overlay/install.json")) {
    if (Test-Path -LiteralPath $path) { throw "Unexpected file after uninstall $path" }
}
if ((Get-Content "$mod/config.toml") -ne 'preserve = true' -or
    (Get-Content "$runtime/.rsmm_state") -ne 'preserve' -or !(Test-Path -LiteralPath "$game/winhttp.dll")) {
    throw 'Uninstall changed settings, runtime data or the shared loader'
}
# A missing game must never silently discard the install record or reapply the profile.
try {
    Invoke-BuddySetup 'viewer,overlay'
    $before = Get-Content -Raw -LiteralPath "$game/commands"
    Rename-Item -LiteralPath $exe -NewName 'moved.exe'
    $failure = Start-Process $uninstaller -ArgumentList $options -Wait -PassThru -WindowStyle Hidden
    if (!$failure.ExitCode -or !(Test-Path -LiteralPath "$destination/overlay/install.json")) {
        throw 'Missing game bypassed the local-only confirmation'
    }
    $result = Start-Process $uninstaller -ArgumentList "$options /LOCALONLY=1" -Wait -PassThru -WindowStyle Hidden
    if ($result.ExitCode -or (Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $play) -or
        (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath "$destination/overlay/install.json") -or
        !(Test-Path -LiteralPath "$mod/init.lua") -or !(Test-Path -LiteralPath "$runtime/init.lua") -or
        (Get-Content -Raw -LiteralPath "$game/commands") -ne $before) {
        throw 'Local-only removal failed or touched the external installation'
    }
} finally {
    if (Test-Path -LiteralPath "$game/moved.exe") {
        Rename-Item -LiteralPath "$game/moved.exe" -NewName 'Ravenswatch.exe'
    }
    if (Test-Path -LiteralPath $uninstaller) {
        Start-Process $uninstaller -ArgumentList $options -Wait -WindowStyle Hidden
    }
}
if ((Resolve-Path -LiteralPath $sandbox).Path -eq $sandbox -and
    (Split-Path -Leaf $sandbox) -like 'Buddy RSMM *' -and (Test-Path -LiteralPath "$game/test-only")) {
    Remove-Item -LiteralPath $sandbox -Recurse -Force
}
