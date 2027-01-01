# Run from any working directory. Keep Cargo's normal command-line and environment overrides.
param(
    [ValidateSet('Debug','Release','Test','Visual')][string]$Task='Debug',
    [switch]$Offline
)
$ErrorActionPreference='Stop'
$flags = @()
if ($Offline) { $flags += '--offline' }
Push-Location -LiteralPath "$PSScriptRoot/.."
try {
    switch ($Task) {
        Debug   { cargo build --locked --workspace @flags }
        Release { cargo build --locked --release -p localvnc @flags }
        Test    { cargo test --locked --workspace --all-targets @flags -- --test-threads=1 }
        Visual  {
            # NSH launches Cargo itself. Pass the resolved output directory to
            # the CLI and preserve an explicitly selected compiler wrapper.
            $meta = cargo metadata --format-version 1 --no-deps --offline --locked
            if ($LASTEXITCODE) { throw 'Cannot resolve Cargo metadata' }
            $target = ($meta | ConvertFrom-Json).target_directory
            if (!$target) { throw 'Cargo target directory is unavailable' }
            $savedTarget = $env:CARGO_TARGET_DIR
            $savedWrapper = $env:RUSTC_WRAPPER
            try {
                $env:CARGO_TARGET_DIR = Join-Path $target 'visual'
                # Reuse only the explicitly configured, absolute LocalVNC adapter.
                if ($null -eq $savedWrapper -and (Test-Path .cargo/config.toml)) {
                    $config = Get-Content .cargo/config.toml -Raw
                    if ($config -match "(?m)^rustc-wrapper\s*=\s*'([A-Za-z]:[\\/][^'\r\n]*[\\/]nsh-rustc-cache\.exe)'\s*$") {
                        $env:RUSTC_WRAPPER = $Matches[1]
                    }
                }
                Set-Location apps/storybook
                nsh test Visual.test.tsx --target windows --headless @flags
            } finally {
                $env:CARGO_TARGET_DIR = $savedTarget
                $env:RUSTC_WRAPPER = $savedWrapper
            }
        }
    }
    if ($LASTEXITCODE) { throw "$Task failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}
