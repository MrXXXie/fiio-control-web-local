param([Parameter(Mandatory=$true)][string]$Exe,[Parameter(Mandatory=$true)][string]$OutputDirectory)
$ErrorActionPreference='Stop'
$exePath=(Resolve-Path -LiteralPath $Exe).Path
$version=(Get-Item -LiteralPath $exePath).VersionInfo.FileVersion
if($version -ne '2.2.2'){throw "Expected 2.2.2, got $version"}
$output=[IO.Path]::GetFullPath($OutputDirectory)
$folder=Join-Path $output 'Studio-2.2.2'
$zip=Join-Path $output 'FIIO-Control-Studio-2.2.2-win-x64.zip'
if((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $zip)){throw 'Refusing to overwrite existing output'}
[void][IO.Directory]::CreateDirectory($folder)
Copy-Item -LiteralPath $exePath -Destination (Join-Path $folder 'FIIO-Control-Studio.exe')
foreach($f in 'Setup.ps1','Install.bat','Uninstall.bat'){Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination $folder}
$repo=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..')).Path
Copy-Item -LiteralPath (Join-Path $repo 'README.md') -Destination $folder
function Hash-File([string]$path){
 $sha=[Security.Cryptography.SHA256]::Create()
 $stream=[IO.File]::OpenRead($path)
 try { [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','') } finally {$stream.Dispose(); $sha.Dispose()}
}
$payload=@('FIIO-Control-Studio.exe','README.md','Setup.ps1','Install.bat','Uninstall.bat')
$checks=foreach($f in $payload){"$(Hash-File (Join-Path $folder $f))  $f"}
$checks|Set-Content -LiteralPath (Join-Path $folder 'SHA256SUMS.txt') -Encoding ascii
& (Join-Path $folder 'Setup.ps1') Verify
Compress-Archive -LiteralPath $folder -DestinationPath $zip -CompressionLevel Optimal
"$(Hash-File $zip)  $(Split-Path -Leaf $zip)"|Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
Write-Output "Package: $zip"
