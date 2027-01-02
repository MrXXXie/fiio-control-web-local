param(
 [Parameter(Mandatory=$true)][string]$Exe,
 [Parameter(Mandatory=$true)][string]$OutputDirectory,
 [Parameter(Mandatory=$true)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint
)
$ErrorActionPreference='Stop'
$exePath=(Resolve-Path -LiteralPath $Exe).Path
$version=(Get-Item -LiteralPath $exePath).VersionInfo.FileVersion
if($version -notin @('2.5.0','2.5.0.0')){throw "Expected version 2.5.0, got $version"}
$output=[IO.Path]::GetFullPath($OutputDirectory)
$folder=Join-Path $output 'Studio-2.5.0'
$zip=Join-Path $output 'FIIO-Control-Studio-2.5.0-win-x64.zip'
if((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $zip)){throw 'Refusing to overwrite existing output'}
$desktop=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$repo=(Resolve-Path -LiteralPath (Join-Path $desktop '..\..')).Path
$notices=Join-Path $desktop 'licenses\WINDOWS-NOTICES.txt'
if(!(Test-Path -LiteralPath $notices -PathType Leaf)){throw 'Required third-party notices missing'}
[void][IO.Directory]::CreateDirectory($folder)
foreach($f in 'Setup.ps1','Install.bat','Uninstall.bat'){Copy-Item -LiteralPath (Join-Path $PSScriptRoot $f) -Destination $folder}
# Place original notices in the installed README payload, covered by the checksum manifest and the ZIP digest.
$projectReadme=[IO.File]::ReadAllText((Join-Path $repo 'README.md'))
# Offline ZIP does not contain repository docs; do not leave installed README links dangling.
$sourceDocs='https://github.com/MrXXXie/fiio-control-web-local/blob/v2.5.0/docs/'
$projectReadme=$projectReadme.Replace('](docs/',(']('+$sourceDocs))
$readme=$projectReadme+[Environment]::NewLine+[Environment]::NewLine+
      [IO.File]::ReadAllText((Join-Path $repo 'LICENSE'))+[Environment]::NewLine+[Environment]::NewLine+
      [IO.File]::ReadAllText($notices)
[IO.File]::WriteAllText((Join-Path $folder 'README.md'),$readme,(New-Object System.Text.UTF8Encoding -ArgumentList $true))
& (Join-Path $desktop 'scripts\Sign-Studio.ps1') -Package $folder -Binary $exePath -Thumbprint $Thumbprint
if(!$?){throw 'Signing / Authenticode / payload check failed'}
Compress-Archive -LiteralPath $folder -DestinationPath $zip -CompressionLevel Optimal
$hash=(Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
"$hash  $(Split-Path -Leaf $zip)"|Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
Write-Output "Public signed package SHA256: $hash"
