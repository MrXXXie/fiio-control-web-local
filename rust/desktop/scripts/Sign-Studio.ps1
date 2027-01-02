param([string]$Package,[ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint='051B1A478A06DB1900E1DBD40F3879935F9126EB',
      [string]$Binary=(Join-Path $PSScriptRoot '..\target\release\FIIO-Control-Studio.exe'))
$ErrorActionPreference='Stop'
$pin='051B1A478A06DB1900E1DBD40F3879935F9126EB'
if ($Thumbprint -ne $pin) { throw 'Unexpected code signing identity.' }
$kitRoot=Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$tool=(Get-ChildItem -LiteralPath $kitRoot -Directory | Where-Object Name -match '^\d+\.\d+\.\d+\.\d+$' |
  Sort-Object { [version]$_.Name } -Descending | ForEach-Object { Join-Path $_.FullName 'x64\signtool.exe' } |
  Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1)
if (!$tool) { throw 'Windows SDK x64 signtool not found.' }
$cert=Get-Item "Cert:\CurrentUser\My\$Thumbprint"
if (!$cert.HasPrivateKey -or $cert.NotAfter -lt (Get-Date)) {throw 'Signing certificate unavailable'}
function Confirm-StudioSignature([string]$path){
  $file=Split-Path -Leaf $path
  $existing=Get-AuthenticodeSignature -LiteralPath $path
  if ($existing.Status -eq 'NotSigned') {
    Set-AuthenticodeSignature -LiteralPath $path -Certificate $cert -HashAlgorithm SHA256 -IncludeChain Signer | Out-Null
  }
  $sig=Get-AuthenticodeSignature -LiteralPath $path
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Thumbprint -ne $Thumbprint) { throw "$file signature check failed: $($sig.StatusMessage)" }
  & $tool verify /pa $path
  if ($LASTEXITCODE) { throw "signtool verify /pa failed: $file" }
  Write-Host "$file $($sig.Status) $($sig.SignerCertificate.Subject)"
}
$exe='FIIO-Control-Studio.exe'
$Binary=(Resolve-Path -LiteralPath $Binary).Path
$item=Get-Item -LiteralPath $Binary
if ($item.Name -ne $exe -or $item.VersionInfo.ProductName -ne 'FIIO Control Studio' -or $item.Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Unexpected Studio binary'}
Confirm-StudioSignature $Binary
if (!$Package) {return}
$dir=(Resolve-Path -LiteralPath $Package).Path
$dest=Join-Path $dir $exe
if (Test-Path -LiteralPath $dest) {throw 'Package already contains an executable'}
Copy-Item -LiteralPath $Binary -Destination $dest
if ((Get-FileHash -LiteralPath $Binary).Hash -ne (Get-FileHash -LiteralPath $dest).Hash){throw 'Package differs from signed target'}
Confirm-StudioSignature $dest
Confirm-StudioSignature (Join-Path $dir 'Setup.ps1')
$sum=foreach($file in $exe,'README.md','Setup.ps1','Install.bat','Uninstall.bat'){
  (Get-FileHash -LiteralPath (Join-Path $dir $file) -Algorithm SHA256).Hash+'  '+$file
}
$sum|Set-Content -Encoding ascii -LiteralPath "$dir\SHA256SUMS.txt"
powershell.exe -NoProfile -ExecutionPolicy AllSigned -File "$dir\Setup.ps1" Verify
if ($LASTEXITCODE) { throw 'Signed package verification failed' }
