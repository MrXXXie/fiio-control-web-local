param([string]$Action)
$ErrorActionPreference = 'Stop'
if ($Action -notin @('Install','Uninstall','Verify')) { throw 'Specify Install, Uninstall or Verify explicitly.' }
$name = 'FIIO Control Studio 2.2.2'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FIIO-Control-Studio-222'
$payload = @('FIIO-Control-Studio.exe','README.md','Setup.ps1','Install.bat','Uninstall.bat')
$manifest = 'SHA256SUMS.txt'
$files = $payload + $manifest
function Get-StudioHash([string]$path) {
  $sha = [Security.Cryptography.SHA256]::Create()
  $stream = [IO.File]::OpenRead($path)
  try { return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','') }
  finally { $stream.Dispose(); $sha.Dispose() }
}
function Verify-Payload([string]$dir) {
  $sums = @{}
  $lines = @(Get-Content -LiteralPath (Join-Path $dir $manifest))
  foreach ($line in $lines) {
    if ($line -notmatch '^([0-9A-Fa-f]{64})  ([A-Za-z0-9_.-]+)$') { throw 'Invalid checksum manifest.' }
    if ($sums.ContainsKey($Matches[2])) { throw 'Duplicate manifest entry.' }
    $sums[$Matches[2]] = $Matches[1].ToUpperInvariant()
  }
  if ($sums.Count -ne $payload.Count) { throw 'Manifest entry count mismatch.' }
  foreach ($file in $payload) {
    $path = Join-Path $dir $file
    if (!(Test-Path -LiteralPath $path -PathType Leaf) -or !$sums.ContainsKey($file)) { throw "Missing payload $file" }
    if ((Get-StudioHash $path) -ne $sums[$file]) { throw "Checksum mismatch: $file" }
  }
}
if ($Action -eq 'Verify') { Verify-Payload $PSScriptRoot; Write-Host 'All package payload checksums match.'; return }
$install = $Action -eq 'Install'
$dest = $PSScriptRoot
if ($install) {
  Verify-Payload $PSScriptRoot
  $base = $env:FIIO_BASE
  if (!$base) { $base = Join-Path $env:LOCALAPPDATA 'Programs' }
  $dest = [IO.Path]::GetFullPath((Join-Path $base $name))
}
$previous = (Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).InstallLocation
if ($previous -and $dest -ne $previous) { throw "This version already has an installation at $previous." }
if (!$install -and (!$previous -or (Split-Path -Leaf $dest) -ne $name)) { throw 'No matching 2.2.2 installation.' }
$exe = Join-Path $dest $payload[0]
if (Get-Process -Name FIIO-Control-Studio -ErrorAction SilentlyContinue | Where-Object Path -eq $exe) { throw 'Close 2.2.2 before continuing.' }
$ws = New-Object -ComObject WScript.Shell
$links = foreach ($folder in 'Desktop','Programs') { Join-Path ([Environment]::GetFolderPath($folder)) "$name.lnk" }
if ($install) {
  foreach ($link in $links) {
    if ((Test-Path -LiteralPath $link) -and $ws.CreateShortcut($link).TargetPath -ne $exe) { throw "Shortcut conflict: $link" }
  }
  if (Test-Path -LiteralPath $dest) {
    if (!$previous) { throw "Destination already exists: $dest. No files overwritten." }
    Verify-Payload $dest
    foreach ($file in $files) {
      if ((Get-StudioHash (Join-Path $dest $file)) -ne (Get-StudioHash (Join-Path $PSScriptRoot $file))) { throw "Existing 2.2.2 differs; no overwrite: $file" }
    }
  } else {
    [void][IO.Directory]::CreateDirectory($dest)
    foreach ($file in $files) { Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination $dest }
    Verify-Payload $dest
  }

  [void](New-Item -Path $key -Force)
  $values = @{DisplayName=$name;DisplayVersion='2.2.2';InstallLocation=$dest;DisplayIcon=$exe;UninstallString=('"'+(Join-Path $dest 'Uninstall.bat')+'"')}
  foreach ($k in $values.Keys) { Set-ItemProperty -LiteralPath $key -Name $k -Value $values[$k] }
  foreach ($link in $links) { $sc=$ws.CreateShortcut($link);$sc.TargetPath=$exe;$sc.WorkingDirectory=$dest;$sc.IconLocation="$exe,0";$sc.Save() }
  Write-Host "Installed separately to $dest"
} else {
  foreach ($link in $links) { if ((Test-Path -LiteralPath $link) -and $ws.CreateShortcut($link).TargetPath -eq $exe) { Remove-Item -LiteralPath $link } }
  foreach ($file in $files) { $path=Join-Path $dest $file; if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path } }
  Remove-Item -LiteralPath $key
  if (!(Get-ChildItem -LiteralPath $dest -Force)) { [IO.Directory]::Delete($dest) }
  Write-Host '2.2.2 removed. Preferences and other versions retained.'
}




