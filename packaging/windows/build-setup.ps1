param(
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$BinaryDirectory,
    [Parameter(Mandatory)][string]$OutputName
)
$ErrorActionPreference = 'Stop'
$stage = (Resolve-Path -LiteralPath $BinaryDirectory).Path
$target = (Resolve-Path -LiteralPath "$PSScriptRoot/../../target").Path
# Use the existing Linux RSMM installer code without requiring Python on the player's PC.
$archive = 'python-3.14.4-embed-amd64.zip'
$python = Join-Path $target $archive
if (!(Test-Path -LiteralPath $python)) {
    Invoke-WebRequest -Uri "https://www.python.org/ftp/python/3.14.4/$archive" -OutFile $python
}
if ((Get-FileHash -LiteralPath $python -Algorithm SHA256).Hash -ne 'cda80a9b1e75c0f1b4f9872ca1b417f0d19bce32facc811aea9180e70fad5fb9') {
    throw 'Embedded Python checksum mismatch'
}
Expand-Archive -LiteralPath $python -DestinationPath "$target/python-3.14.4" -Force

$installer = Join-Path $target 'innosetup-7.1.1-x64.exe'
$compiler = Join-Path $target 'inno-portable'
if (!(Test-Path -LiteralPath $installer)) {
    Invoke-WebRequest -Uri 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe' -OutFile $installer
}
if ((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0') {
    throw 'Inno Setup compiler checksum mismatch'
}
$options = '/PORTABLE=1 /CURRENTUSER /VERYSILENT /NOICONS /SUPPRESSMSGBOXES /NORESTART /DIR="{0}"' -f $compiler
$result = Start-Process $installer -ArgumentList $options -Wait -PassThru -WindowStyle Hidden
if ($result.ExitCode) { throw "Cannot prepare Inno Setup ($($result.ExitCode))" }

& "$compiler/ISCC.exe" /Qp "/DAppVersion=$Version" "/DSourceDir=$stage" "/O$target" "/F$OutputName" "$PSScriptRoot/buddy.iss"
if ($LASTEXITCODE) { throw "Inno Setup compilation failed ($LASTEXITCODE)" }
