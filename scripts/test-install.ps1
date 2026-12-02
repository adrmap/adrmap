# Tests install.ps1 against a fake release built from a local binary (no network needed).
#
#   ./scripts/test-install.ps1 target/release/adrmap.exe
param([Parameter(Mandatory)][string]$Bin)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path ([IO.Path]::GetTempPath()) ("adrmap-test-" + [Guid]::NewGuid())
$archive = 'adrmap-x86_64-pc-windows-msvc.zip'

function New-Release([string]$dir, [switch]$Tampered) {
    New-Item -ItemType Directory -Force (Join-Path $dir 'pkg') | Out-Null
    Copy-Item $Bin (Join-Path $dir 'pkg/adrmap.exe')
    $zip = Join-Path $dir $archive
    Compress-Archive -Path (Join-Path $dir 'pkg/*') -DestinationPath $zip
    $hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
    Set-Content -Path (Join-Path $dir 'checksums.txt') -Value "$hash  $archive"
    if ($Tampered) { Add-Content -Path $zip -Value 'tampered' }
}

function Invoke-Install([string]$installDir, [string]$release) {
    $env:ADRMAP_INSTALL_DIR = $installDir
    $env:ADRMAP_RELEASE_URL = ([Uri](Resolve-Path $release).Path).AbsoluteUri
    $env:ADRMAP_NO_MODIFY_PATH = '1'
    pwsh -NoProfile -File (Join-Path $root 'install.ps1') 2>&1 | Out-String
    $LASTEXITCODE
}

try {
    Write-Host '== installs and verifies the checksum'
    New-Release (Join-Path $work 'release')
    $out, $code = Invoke-Install (Join-Path $work 'ok') (Join-Path $work 'release')
    Write-Host $out
    if ($code -ne 0) { throw 'install failed' }
    $version = & (Join-Path $work 'ok/adrmap.exe') --version
    if (-not $version.StartsWith('adrmap ')) { throw "installed binary does not run: $version" }

    Write-Host '== refuses an archive whose checksum does not match'
    New-Release (Join-Path $work 'bad-release') -Tampered
    $out, $code = Invoke-Install (Join-Path $work 'bad') (Join-Path $work 'bad-release')
    Write-Host $out
    if ($code -eq 0) { throw 'install succeeded with a bad checksum' }
    if ($out -notmatch 'checksum mismatch') { throw 'no checksum mismatch message' }
    if (Test-Path (Join-Path $work 'bad/adrmap.exe')) { throw 'binary was installed despite the checksum mismatch' }

    Write-Host 'all install.ps1 tests passed'
} finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

# The checksum test leaves $LASTEXITCODE at 1; every check above passed.
exit 0
