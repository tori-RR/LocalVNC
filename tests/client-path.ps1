# Use Cargo's actual output directory, including machine-local configuration.
param([ValidateSet('debug','release')][string]$Profile='release')
$ErrorActionPreference='Stop'
Push-Location -LiteralPath "$PSScriptRoot/../desktop/nsh"
try {
    $json = cargo metadata --format-version 1 --no-deps --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'Unable to resolve the LocalVNC Cargo workspace' }
    $target = ($json | ConvertFrom-Json).target_directory
    if (!$target) { throw 'Cargo did not return a target directory' }
    (Resolve-Path -LiteralPath "$target/$Profile/LocalVNC.exe").Path
} finally {
    Pop-Location
}
