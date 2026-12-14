# Senion installer for Windows (PowerShell 5.1 and 7).
#
#   irm https://github.com/Neveloopp/senion/releases/latest/download/install.ps1 | iex
#
# It downloads the x86_64 binary, verifies its SHA-256, installs it under
# %LOCALAPPDATA%\Programs\senion, adds that directory to the user PATH and
# runs a smoke test. No administrator rights are required.
#
# Environment:
#   SENION_VERSION       install a specific version instead of the latest
#   SENION_INSTALL_DIR   destination directory
#   SENION_REPO          GitHub repository (default: Neveloopp/senion)
#   SENION_BIN           install this binary instead of downloading one
#   SENION_BASE_URL      override the download base URL (mirrors and tests)
#   SENION_REQUIRE_SIGNATURE=1  fail when the Ed25519 signature cannot be checked

$ErrorActionPreference = "Stop"

# Release signing key (Ed25519). The paired public key also lives in
# keys/release-ed25519.pem and is embedded in the `sen` binary.
$ReleasePublicKey = @"
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAChupuledHuUx5NWShKD8kGV42yBAJlMePlL0j3PwojY=
-----END PUBLIC KEY-----
"@

function Verify-Release([string]$Base, [string]$Tmp) {
    $sums = Join-Path $Tmp "SHA256SUMS"
    $signature = Join-Path $Tmp "SHA256SUMS.ed25519"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$Base/SHA256SUMS.ed25519" -OutFile $signature
    } catch {
        if ($env:SENION_REQUIRE_SIGNATURE -eq "1") {
            throw "the release does not publish a SHA256SUMS.ed25519 signature"
        }
        Write-Host "  warning: release signature not available; only SHA-256 was checked"
        return
    }

    $sen = Get-Command sen -ErrorAction SilentlyContinue
    if ($sen) {
        $output = & $sen.Source verify-release $sums $signature 2>&1
        if ($LASTEXITCODE -eq 0) {
            Write-Host "  release signature verified"
            return
        }
        if (($output | Out-String) -notmatch "usage: sen verify-release") {
            throw "release signature verification failed"
        }
    }

    $openssl = Get-Command openssl -ErrorAction SilentlyContinue
    if ($openssl) {
        $keyPath = Join-Path $Tmp "release-ed25519.pem"
        Set-Content -Path $keyPath -Value $ReleasePublicKey -NoNewline
        $output = & $openssl.Source pkeyutl -verify -pubin -inkey $keyPath `
            -rawin -in $sums -sigfile $signature 2>&1
        if ($LASTEXITCODE -eq 0) {
            Write-Host "  release signature verified"
            return
        }
        throw "release signature is not valid"
    }

    if ($env:SENION_REQUIRE_SIGNATURE -eq "1") {
        throw "no Ed25519 verifier available (install openssl or sen)"
    }
    Write-Host "  warning: release signature not verified; only SHA-256 was checked"
}

function Main {
    $repo = if ($env:SENION_REPO) { $env:SENION_REPO } else { "Neveloopp/senion" }
    if ($repo -notmatch '^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$') {
        throw "SENION_REPO must look like owner/repository"
    }
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw "Senion currently ships only an x86_64 Windows binary"
    }

    $asset = "senion-windows-x86_64.zip"
    if ($env:SENION_VERSION) {
        $base = "https://github.com/$repo/releases/download/v$($env:SENION_VERSION)"
    } else {
        $base = "https://github.com/$repo/releases/latest/download"
    }
    if ($env:SENION_BASE_URL) {
        $base = $env:SENION_BASE_URL.TrimEnd("/")
    }

    $dest = if ($env:SENION_INSTALL_DIR) {
        $env:SENION_INSTALL_DIR
    } else {
        Join-Path $env:LOCALAPPDATA "Programs\senion"
    }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null

    if ($env:SENION_BIN) {
        Copy-Item -Force $env:SENION_BIN (Join-Path $dest "sen.exe")
    } else {
        $tmp = Join-Path ([IO.Path]::GetTempPath()) ("senion-" + [Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tmp | Out-Null
        try {
            $archive = Join-Path $tmp $asset
            $sums = Join-Path $tmp "SHA256SUMS"
            Write-Host "  downloading $base/$asset"
            Invoke-WebRequest -UseBasicParsing -Uri "$base/$asset" -OutFile $archive
            Invoke-WebRequest -UseBasicParsing -Uri "$base/SHA256SUMS" -OutFile $sums
            Verify-Release $base $tmp

            $line = Select-String -Path $sums -Pattern ([regex]::Escape($asset) + '\s*$') |
                Select-Object -First 1
            if (-not $line) { throw "SHA256SUMS has no entry for $asset" }
            $expected = ($line.Line -split '\s+')[0].ToLowerInvariant()
            $actual = (Get-FileHash -Algorithm SHA256 -Path $archive).Hash.ToLowerInvariant()
            if ($actual -ne $expected) { throw "SHA-256 mismatch for $asset" }

            Expand-Archive -Path $archive -DestinationPath (Join-Path $tmp "unpack") -Force
            $binary = Get-ChildItem -Path (Join-Path $tmp "unpack") -Filter "sen.exe" -Recurse |
                Select-Object -First 1
            if (-not $binary) { throw "$asset does not contain sen.exe" }
            Copy-Item -Force $binary.FullName (Join-Path $dest "sen.exe")
        } finally {
            Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
        }
    }

    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if ($userPath) { $entries = $userPath -split ';' | Where-Object { $_ } }
    if ($entries -notcontains $dest) {
        $newPath = if ($userPath) { "$userPath;$dest" } else { $dest }
        [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
        Write-Host "Abre una terminal nueva para actualizar PATH."
    }
    $env:Path = "$dest;$env:Path"

    Write-Host ""
    Write-Host "Installed $(& (Join-Path $dest 'sen.exe') version) in $dest"
    & (Join-Path $dest "sen.exe") doctor
    $hello = & (Join-Path $dest "sen.exe") -e 'echo("hola")'
    if ($hello -ne "hola") { throw "unexpected hello output: $hello" }
    Write-Host ""
    Write-Host "Listo: usa sen run archivo.sen"
}

Main
