# Run from Git Bash on a Windows machine without an installed copy.
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{AD860892-56E4-4382-BCED-86E0A72A158D}_is1'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Ravenswatch Buddy\Ravenswatch Buddy.lnk'
if ((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $shortcut)) {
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
