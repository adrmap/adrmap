# Installs adrmap from its GitHub Release on Windows (x86_64).
#
#   irm https://raw.githubusercontent.com/adrmap/adrmap/main/install.ps1 | iex
#
# Environment:
#   ADRMAP_VERSION      release tag to install, e.g. v0.1.0 (default: the latest release)
#   ADRMAP_INSTALL_DIR  where to put adrmap.exe (default: %LOCALAPPDATA%\Programs\adrmap\bin)
#   ADRMAP_RELEASE_URL  base URL of the release assets (for testing and mirrors)
#   ADRMAP_NO_MODIFY_PATH=1  do not add the install directory to the user PATH

# Everything runs in a script block, so `| iex` leaves the caller's session settings alone.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $repo = 'adrmap/adrmap'

    $arch = $env:PROCESSOR_ARCHITECTURE
    if ($env:PROCESSOR_ARCHITEW6432) { $arch = $env:PROCESSOR_ARCHITEW6432 }
    if ($arch -ne 'AMD64') {
        throw "adrmap-install: unsupported platform: Windows $arch (only Windows x86_64 has a prebuilt binary)"
    }
    $target = 'x86_64-pc-windows-msvc'
    $archive = "adrmap-$target.zip"

    $version = $env:ADRMAP_VERSION
    if ($env:ADRMAP_RELEASE_URL) {
        $base = $env:ADRMAP_RELEASE_URL
    } elseif ($version) {
        $base = "https://github.com/$repo/releases/download/$version"
    } else {
        $base = "https://github.com/$repo/releases/latest/download"
    }
    $installDir = $env:ADRMAP_INSTALL_DIR
    if (-not $installDir) { $installDir = Join-Path $env:LOCALAPPDATA 'Programs\adrmap\bin' }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("adrmap-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $label = if ($version) { $version } else { 'the latest release' }
        Write-Host "adrmap-install: downloading $label for $target"
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        foreach ($name in $archive, 'checksums.txt') {
            $uri = [Uri]"$base/$name"
            if ($uri.IsFile) {
                # file:// release URLs (tests, local mirrors): Invoke-WebRequest only speaks HTTP.
                Copy-Item $uri.LocalPath (Join-Path $tmp $name)
            } else {
                Invoke-WebRequest -UseBasicParsing -Uri $uri -OutFile (Join-Path $tmp $name)
            }
        }

        $expected = $null
        foreach ($line in Get-Content (Join-Path $tmp 'checksums.txt')) {
            $parts = $line -split '\s+', 2
            if ($parts.Count -eq 2 -and $parts[1].TrimStart('*') -eq $archive) { $expected = $parts[0].ToLower() }
        }
        if (-not $expected) { throw "adrmap-install: $archive is not listed in checksums.txt" }
        $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $archive)).Hash.ToLower()
        if ($expected -ne $actual) {
            throw "adrmap-install: checksum mismatch for $archive (expected $expected, got $actual); nothing was installed"
        }

        Expand-Archive -Path (Join-Path $tmp $archive) -DestinationPath (Join-Path $tmp 'out')
        $exe = Join-Path $tmp 'out\adrmap.exe'
        if (-not (Test-Path $exe)) { throw "adrmap-install: $archive does not contain adrmap.exe" }
        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        Copy-Item -Force $exe (Join-Path $installDir 'adrmap.exe')
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }

    $installed = Join-Path $installDir 'adrmap.exe'
    Write-Host "adrmap-install: installed $(& $installed --version) to $installed"

    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = @($userPath -split ';' | Where-Object { $_ })
    if ($entries -contains $installDir) { return }
    if ($env:ADRMAP_NO_MODIFY_PATH -eq '1') {
        Write-Host "adrmap-install: add $installDir to your PATH to run adrmap"
        return
    }
    [Environment]::SetEnvironmentVariable('Path', (($entries + $installDir) -join ';'), 'User')
    $env:Path = "$env:Path;$installDir"
    Write-Host "adrmap-install: added $installDir to your user PATH (open a new terminal to pick it up)"
}
