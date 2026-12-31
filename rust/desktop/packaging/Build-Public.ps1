param([string]$TargetDirectory, [string[]]$AdditionalPrivatePrefix=@())
$ErrorActionPreference='Stop'
$desktop=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$repo=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..')).Path
if(!$TargetDirectory){$TargetDirectory=Join-Path $desktop 'target-public'}
$target=[IO.Path]::GetFullPath($TargetDirectory)
$previousTarget=$env:CARGO_TARGET_DIR
$previousFlags=$env:CARGO_ENCODED_RUSTFLAGS
$flags=@("--remap-path-prefix=$env:USERPROFILE=/build/user","--remap-path-prefix=$repo=/build/fiio")
$flags+="--remap-path-prefix=$target=/build/target"
if($env:CARGO_HOME){$flags+=("--remap-path-prefix=$env:CARGO_HOME=/build/cargo")}
foreach($prefix in $AdditionalPrivatePrefix){if($prefix){$flags+=("--remap-path-prefix=$prefix=/build/private")}}
$flags+=@('-C','link-arg=/PDBALTPATH:%_PDB%')
try{
  $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
  $env:CARGO_TARGET_DIR=$target
  Push-Location $desktop
  try{
    cargo fmt --check
    if($LASTEXITCODE){throw 'Desktop fmt check failed'}
    cargo build --release --locked
    if($LASTEXITCODE){throw 'Release build failed'}
    cargo test --release --locked
    if($LASTEXITCODE){throw 'Desktop tests failed'}
  }finally{Pop-Location}
  Push-Location (Join-Path $desktop '..\protocol')
  try{
    cargo test --release --locked
    if($LASTEXITCODE){throw 'Protocol tests failed'}
  }finally{Pop-Location}
  Write-Output "Public EXE: $(Join-Path $target 'release\FIIO-Control-Studio.exe')"
}finally{
  $env:CARGO_TARGET_DIR=$previousTarget
  $env:CARGO_ENCODED_RUSTFLAGS=$previousFlags
}
