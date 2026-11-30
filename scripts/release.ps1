<#
.SYNOPSIS
  Build a release, sign the update manifest and lay out the files to upload.

.EXAMPLE
  .\scripts\release.ps1 -Notes "首个正式版"

  Output in dist\<version>\ :
    SusuanToken-Connect.exe                    -> /downloads/connect-lite/SusuanToken-Connect.exe   (website download button)
    releases\<version>\SusuanToken-Connect-<version>.exe -> /downloads/connect-lite/releases/<version>/ (immutable)
    latest.json                                -> /downloads/connect-lite/latest.json (Cache-Control: no-store)
#>
param(
  [Parameter(Mandatory = $true)][string]$Notes,
  [string]$Key = "$env:USERPROFILE\.susuan-connect-release\update.key",
  [string]$BaseUrl = "https://susuantoken.com/downloads/connect-lite"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:PATH = "$env:LOCALAPPDATA\mingw-winlibs\mingw64\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"

if (-not (Test-Path $Key)) { throw "Update signing key not found: $Key" }
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Version $version"

cargo test --quiet
if ($LASTEXITCODE -ne 0) { throw "tests failed" }
cargo build --release --bin susuan-connect --bin sign
if ($LASTEXITCODE -ne 0) { throw "build failed" }

$out = Join-Path $root "dist\$version"
$rel = Join-Path $out "releases\$version"
New-Item -ItemType Directory -Force $rel | Out-Null
$name = "SusuanToken-Connect-$version.exe"
Copy-Item target\release\susuan-connect.exe (Join-Path $rel $name) -Force
Copy-Item target\release\susuan-connect.exe (Join-Path $out 'SusuanToken-Connect.exe') -Force

$url = "$BaseUrl/releases/$version/$name"
$sha = & target\release\sign.exe manifest $Key (Join-Path $rel $name) $version $url $Notes (Join-Path $out 'latest.json')
if ($LASTEXITCODE -ne 0) { throw "signing failed" }

Write-Host ""
Write-Host "SHA256  $sha"
Write-Host "Size    $((Get-Item (Join-Path $rel $name)).Length) bytes"
Write-Host "Output  $out"
Write-Host "Upload releases\ first, then SusuanToken-Connect.exe, then latest.json last."
