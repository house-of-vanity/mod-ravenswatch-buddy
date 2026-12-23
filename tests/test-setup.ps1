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
    $argsList = $options + (' /DIR="{0}" /TYPE=viewer' -f $destination)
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

$game = Join-Path ([IO.Path]::GetTempPath()) "Buddy Профиль $([guid]::NewGuid())"
try {
    New-Item -ItemType Directory -Path $game | Out-Null
    $argsList = $options + (' /DIR="{0}" /GAME="{1}"' -f $destination,$game)
    $result = Start-Process $setup -ArgumentList $argsList -Wait -PassThru
    if (!$result.ExitCode) { throw 'Accepted an empty game folder' }
    New-Item -ItemType File -Path "$game/Ravenswatch.exe" | Out-Null
    $result = Start-Process $setup -ArgumentList $argsList -Wait -PassThru
    if ($result.ExitCode) { throw 'Bridge setup failed' }
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($play)
    if ($link.TargetPath -ne "$destination\BuddyViewer.exe" -or
        $link.Arguments -ne 'play --launch') { throw 'Wrong Bridge shortcut' }
    if ([IO.File]::ReadAllText("$destination/game.txt") -ne $game) { throw 'Game folder not saved' }
    $upgrade = $options + (' /DIR="{0}" /TYPE=both' -f $destination)
    $result = Start-Process $setup -ArgumentList $upgrade -Wait -PassThru
    if ($result.ExitCode -or [IO.File]::ReadAllText("$destination/game.txt") -ne $game) {
        throw 'Upgrade lost the selected Steam folder'
    }
    if (@(Get-ChildItem -Force $game).Count -ne 1) { throw 'Setup modified the game folder' }
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        $result = Start-Process $uninstaller -ArgumentList $options -Wait -PassThru
        if ($result.ExitCode) { throw 'Bridge uninstall failed' }
    }
    Remove-Item -LiteralPath $game -Recurse -Force
}
if ((Test-Path $play) -or (Test-Path "$destination/game.txt")) { throw 'Incomplete cleanup' }
