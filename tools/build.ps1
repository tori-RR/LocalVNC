#requires -Version 7.0
# Run from any working directory. Restore the caller's build environment on exit.
param(
    [ValidateSet('Debug','Release','Test','Visual')][string]$Task='Debug',
    [switch]$NoAsm,
    [switch]$Offline
)
$ErrorActionPreference='Stop'
$flags = @()
if ($Offline) { $flags += '--offline' }
$vars = 'OPENSSL_DIR','OPENSSL_NO_VENDOR','OPENSSL_STATIC','CARGO_ENCODED_RUSTFLAGS'
$saved = @{}
foreach ($name in $vars) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
Push-Location -LiteralPath "$PSScriptRoot/.."
try {
    $meta = cargo metadata --format-version 1 --no-deps --offline --locked
    if ($LASTEXITCODE) { throw 'Cannot resolve Cargo metadata' }
    $target = ($meta | ConvertFrom-Json).target_directory
    if (!$target) { throw 'Cargo target directory is unavailable' }
    if ($NoAsm -and $Task -eq 'Visual') { throw 'Visual does not build the OpenSSL client.' }
    $config = if (Test-Path .cargo/config.toml) { Get-Content .cargo/config.toml -Raw }

    # A machine-local [env] entry also works for direct Cargo commands.
    if ($Task -ne 'Visual') {
        # Use a separate SDK for each mode. Cargo inherits the selected OPENSSL_DIR
        # only while this script runs, including when overriding the local default.
        $key = if ($NoAsm) { 'LOCALVNC_OPENSSL_NOASM_DIR' } else { 'OPENSSL_DIR' }
        $sdk = [Environment]::GetEnvironmentVariable($key)
        if ($config -match "(?m)^$key\s*=\s*'([^'\r\n]+)'\s*$") {
            if ($sdk -and [IO.Path]::GetFullPath($sdk) -ne [IO.Path]::GetFullPath($Matches[1])) {
                throw "Remove the conflicting $key override or update .cargo/config.toml."
            }
            $sdk = $Matches[1]
        }
        if (!$sdk) {
            $folder = if ($NoAsm) { 'localvnc-openssl' } else { 'localvnc-openssl-nasm' }
            $sdk = Join-Path $target $folder
        }
        if (Get-ChildItem Env: | Where-Object Name -Match '^(X86_64_PC_WINDOWS_MSVC_OPENSSL_.+|OPENSSL_(LIB_DIR|INCLUDE_DIR|LIBS))$') {
            throw 'Remove OpenSSL library, header or target overrides before building.'
        }
        if (!(Test-Path -LiteralPath $sdk)) {
            $argsForSdk = @()
            if ($NoAsm) { $argsForSdk += '-NoAsm' }
            if ($Offline) { $argsForSdk += '-Offline' }
            & "$PSHOME/pwsh.exe" -NoProfile -File "$PSScriptRoot/build-openssl.ps1" -Destination $sdk @argsForSdk
            if ($LASTEXITCODE) { throw 'OpenSSL build failed' }
        }
        & "$PSScriptRoot/build-openssl.ps1" -Destination $sdk -VerifyOnly -NoAsm:$NoAsm
        $mode = if ($NoAsm) { 'no-asm' } else { 'NASM' }
        Write-Host "Static OpenSSL ($mode): $sdk"
        $env:OPENSSL_DIR = (Resolve-Path -LiteralPath $sdk).Path
        $env:OPENSSL_NO_VENDOR = '1'
        $env:OPENSSL_STATIC = '1'
    }
    if ($Task -eq 'Release') {
        $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME/.cargo" }
        $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { "$HOME/.rustup" }
        $rustFlags = @()
        if ($env:CARGO_ENCODED_RUSTFLAGS) { $rustFlags += $env:CARGO_ENCODED_RUSTFLAGS -split [char]31 }
        elseif ($env:RUSTFLAGS) { $rustFlags += $env:RUSTFLAGS.Trim() -split '\s+' }
        $rustFlags += @(
            "--remap-path-prefix=$HOME=/user", "--remap-path-prefix=$PWD=/src",
            "--remap-path-prefix=$cargoHome=/cargo", "--remap-path-prefix=$rustupHome=/rustup",
            "--remap-path-prefix=$([IO.Path]::GetFullPath($target))=/build"
        )
        $env:CARGO_ENCODED_RUSTFLAGS = $rustFlags -join [char]31
    }
    switch ($Task) {
        Debug   { cargo build --locked --workspace @flags }
        Release { cargo build --locked --release -p localvnc @flags }
        Test    { cargo test --locked --workspace --all-targets @flags -- --test-threads=1 }
        Visual  {
            # NSH launches Cargo itself. Pass the resolved output directory to
            # the CLI and preserve an explicitly selected compiler wrapper.
            $savedTarget = $env:CARGO_TARGET_DIR
            $savedWrapper = $env:RUSTC_WRAPPER
            try {
                $env:CARGO_TARGET_DIR = Join-Path $target 'visual'
                # Reuse only the explicitly configured, absolute LocalVNC adapter.
                if ($null -eq $savedWrapper -and $config) {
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
    if ($Task -eq 'Release') {
        # Rust remapping cannot remove source paths embedded in a C library.
        $exe = & "$PSScriptRoot/../tests/client-path.ps1"
        $bytes = [IO.File]::ReadAllBytes($exe)
        if ([BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 60) + 4) -ne 0x8664) {
            throw 'Expected a Windows x64 executable'
        }
        $text = [Text.Encoding]::ASCII.GetString($bytes).Replace('\','/')
        foreach ($path in @($PWD.Path, $HOME, $cargoHome, $rustupHome, $target, $sdk, 'src-tauri/')) {
            if ($text.Contains($path.Replace('\','/'), [StringComparison]::OrdinalIgnoreCase)) {
                throw "Build path embedded in executable: $path"
            }
        }
        if ($text -match 'lib(crypto|ssl)(-[\w-]+)?\.dll') { throw 'Unexpected dynamic OpenSSL dependency' }
        Get-FileHash -LiteralPath $exe
    }
} finally {
    foreach ($name in $vars) {
        if ($null -eq $saved[$name]) { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
        else { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    }
    Pop-Location
}
