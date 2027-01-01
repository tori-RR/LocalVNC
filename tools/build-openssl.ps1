#requires -Version 7.0
# Build in a separate pwsh process so that MSVC and Perl stay local to this tool.
param(
    [Parameter(Mandatory)][string]$Destination,
    [string]$Perl = 'perl.exe',
    [string]$Nasm,
    [switch]$NoAsm,
    [switch]$Offline,
    [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath($Destination, (Get-Location).Path)
$lock = Get-Content "$PSScriptRoot/../Cargo.lock" -Raw
$entry = @($lock -split '(?m)^\[\[package\]\]' | Where-Object { $_ -match '(?m)^name = "openssl-src"' })
if ($entry.Count -ne 1 -or $entry[0] -notmatch '(?m)^version = "([^"]+)"') { throw 'Expected one locked openssl-src package' }
$package = "openssl-src-$($Matches[1])"
if ($entry[0] -notmatch '(?m)^checksum = "([a-f0-9]{64})"') { throw 'Missing openssl-src checksum' }
$checksum = $Matches[1]
$options = @(
    'VC-WIN64A', 'no-asm', 'no-shared', 'no-module', 'no-tests', 'no-comp',
    'no-zlib', 'no-zlib-dynamic', 'no-legacy', 'no-md2', 'no-rc5',
    'no-weak-ssl-ciphers', 'no-capieng', 'no-filenames',
    '--prefix=C:\Program Files\OpenSSL', '--openssldir=C:\Program Files\Common Files\SSL'
)
if ($NoAsm -and $Nasm) { throw 'Choose either -NoAsm or -Nasm <path>.' }
# Preserve the exact option order in existing no-asm SDK manifests.
if (!$NoAsm) { $options = $options | Where-Object { $_ -ne 'no-asm' } }
$manifest = "$root/localvnc-openssl.json"
$libs = @('libcrypto.lib','libssl.lib')
if ($VerifyOnly) {
    $info = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    $headers = "$root/include/openssl/configuration.h"
    $asmDisabled = Select-String -LiteralPath $headers -Pattern '^\s*#\s*define\s+OPENSSL_NO_ASM\b' -Quiet
    if ($asmDisabled -ne $NoAsm.IsPresent -or
        ($NoAsm -and $info.nasm) -or (!$NoAsm -and $info.nasm -notmatch '^NASM version \d')) {
        throw "Wrong OpenSSL SDK mode at $root. Use a NASM SDK by default or select -NoAsm explicitly."
    }
    if ($info.checksum -ne $checksum -or $info.package -ne $package -or
        ($info.options -join '|') -cne ($options -join '|')) {
        throw "OpenSSL source or flags changed. Build a new SDK in an empty directory."
    }
    foreach ($lib in $libs) {
        if ((Get-FileHash -LiteralPath "$root/lib/$lib").Hash -ne $info.libraries.$lib) { throw "OpenSSL mismatch: $lib" }
    }
    if (!(Test-Path "$root/include/openssl/ssl.h") -or
        !(Select-String -LiteralPath $headers -Pattern '^\s*#\s*define\s+OPENSSL_NO_FILENAMES\b' -Quiet)) {
        throw 'Missing OpenSSL headers or no-filenames'
    }
    return
}
if (Test-Path -LiteralPath $root) { throw "Use a new OpenSSL directory: $root" }
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME/.cargo" }
function Find-SourceArchive {
    Get-ChildItem "$cargoHome/registry/cache/*/$package.crate" -File -ErrorAction SilentlyContinue |
        Where-Object { (Get-FileHash -LiteralPath $_.FullName).Hash -eq $checksum } | Select-Object -First 1
}
$archive = Find-SourceArchive
if (!$archive -and !$Offline) {
    cargo fetch --locked --manifest-path "$PSScriptRoot/../Cargo.toml" --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE) { throw 'cargo fetch failed' }
    $archive = Find-SourceArchive
}
if (!$archive) { throw "Missing or invalid $package.crate in Cargo cache. Run cargo fetch --locked." }
if ($env:VSCMD_ARG_TGT_ARCH -ne 'x64' -or !(Get-Command nmake.exe -ErrorAction SilentlyContinue)) {
    $vswhere = "$([Environment]::GetFolderPath('ProgramFilesX86'))\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (!$vs) { throw 'MSVC x64 Build Tools required' }
    Import-Module "$vs/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
    Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
}
$perlExe = (Get-Command $Perl -CommandType Application | Select-Object -First 1).Source
$env:PATH = "$(Split-Path $perlExe);$env:PATH"
$env:LC_ALL = 'C'
$nasmVersion = $null
if (!$NoAsm) {
    if (!$Nasm) { $Nasm = 'nasm.exe' }
    $assembler = (Get-Command $Nasm -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    if (!$assembler) { throw 'Install NASM, pass -Nasm <path>, or explicitly build with -NoAsm.' }
    if ((Split-Path $assembler -Leaf) -ne 'nasm.exe') { throw 'Expected nasm.exe' }
    $env:PATH = "$(Split-Path $assembler);$env:PATH"
    $nasmVersion = & $assembler -v
    if ($LASTEXITCODE -or $nasmVersion -notmatch '^NASM version ') { throw 'NASM unavailable' }
}
if ((& $perlExe -MIPC::Cmd -e 'print $^O') -ne 'MSWin32') { throw 'Native Windows Perl required' }

New-Item -ItemType Directory -Path $root | Out-Null
Push-Location -LiteralPath $root
try {
    tar.exe -xzf $archive.FullName --strip-components 2 "$package/openssl"
    if ($LASTEXITCODE) { throw 'Cannot extract OpenSSL' }
    & $perlExe Configure @options
    if ($LASTEXITCODE) { throw 'OpenSSL Configure failed' }
    nmake.exe /NOLOGO build_libs
    if ($LASTEXITCODE) { throw 'OpenSSL build failed' }
    if (!$NoAsm -and !(Get-ChildItem crypto -Recurse -File -Filter '*aesni*.obj' | Select-Object -First 1)) {
        throw 'No x64 AES-NI object produced'
    }
    New-Item -ItemType Directory lib | Out-Null
    $hashes = @{}
    foreach ($lib in $libs) {
        Copy-Item -LiteralPath $lib -Destination lib
        $hashes[$lib] = (Get-FileHash -LiteralPath "lib/$lib").Hash
    }
    @{ nasm=$nasmVersion; package=$package; checksum=$checksum; options=$options; libraries=$hashes } |
        ConvertTo-Json | Set-Content -LiteralPath $manifest -Encoding utf8
} finally {
    Pop-Location
}
