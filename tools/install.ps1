#requires -Version 7.0
# Deploy a tested Windows Release. Never stop an existing desktop session.
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][string]$EvidenceDirectory
)
$ErrorActionPreference = 'Stop'
$source = & "$PSScriptRoot/../tests/client-path.ps1"
$dest = [IO.Path]::GetFullPath($Directory, $PWD.Path)
$exe = Join-Path $dest 'LocalVNC.exe'
$backupDir = Join-Path $dest '.bak'
$evidence = [IO.Path]::GetFullPath($EvidenceDirectory, $PWD.Path)
if ($exe -eq $source -or (Test-Path -LiteralPath $evidence)) { throw 'Use a separate installation and a new evidence directory' }
foreach ($path in $dest,$exe,$backupDir) {
    if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Refusing a linked target: $path"
    }
}
function Assert-LocalVncIdle {
    if (Get-Process -Name LocalVNC -ErrorAction SilentlyContinue) { throw 'Close LocalVNC before installing' }
}
function Get-ExeHash([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}
Assert-LocalVncIdle
$hash = Get-ExeHash $source
$backup = $null
$old = if (Test-Path -LiteralPath $exe) { Get-ExeHash $exe }
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$staged = Join-Path $dest "LocalVNC.$stamp.stage.exe"
if ($old -and $old -ne $hash) { $backup = Join-Path $backupDir "LocalVNC.$stamp.$($old.Substring(0,12)).exe" }
New-Item -ItemType Directory -Path $evidence | Out-Null
@("Source $source $hash", "Install $exe", "Staging $staged", "Previous $old", "Backup $backup",
  "Retain source.png, installed.png, source.txt, installed.txt and hashes.csv for verification") |
    Set-Content -LiteralPath "$evidence/manifest.txt"
$probe = "$PSScriptRoot/../tests/titlebar.ps1"
& $probe -ExecutablePath $source -ProbeInput -Evidence "$evidence/source.png" | Tee-Object "$evidence/source.txt"
Assert-LocalVncIdle
if ($old -ne $hash) {
    [IO.Directory]::CreateDirectory($backupDir) | Out-Null
    [IO.File]::Copy($source,$staged,$false)
    if ((Get-ExeHash $staged) -ne $hash) { throw "Staging failed: $staged" }
    if ($old) {
        if ((Test-Path -LiteralPath $backup) -or (Get-ExeHash $exe) -ne $old) { throw 'Installation changed during validation' }
        [IO.File]::Replace($staged,$exe,$backup)
        if ((Get-ExeHash $backup) -ne $old) { throw "Backup verification failed: $backup" }
        Write-Output "Backup: $backup"
    } else {
        [IO.File]::Move($staged,$exe)
    }
}
if ((Get-ExeHash $exe) -ne $hash) { throw 'Installed file hash mismatch' }
& $probe -ExecutablePath $exe -ProbeInput -Evidence "$evidence/installed.png" | Tee-Object "$evidence/installed.txt"
if ((Get-ExeHash $exe) -ne $hash) { throw 'Installed file changed during validation' }
$files = @($source,$exe)
if ($old -and $old -ne $hash) { $files += $backup }
Get-FileHash -LiteralPath $files | Export-Csv "$evidence/hashes.csv"
Write-Output "Installed $exe ($hash)"
