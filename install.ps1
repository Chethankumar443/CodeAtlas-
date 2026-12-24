# CodeAtlas CLI (+ optional Desktop .exe / .msi) installer for Windows PowerShell.
# Requires GitHub CLI (`gh`).
# Usage:
#   .\install.ps1
#   $env:CODEATLAS_DESKTOP="1"; .\install.ps1
$ErrorActionPreference = "Stop"

$Repo = "Chethankumar443/CodeAtlas-"
$Version = if ($env:CODEATLAS_VERSION) { $env:CODEATLAS_VERSION } else { "v2.1.0" }
$InstallDir = if ($env:CODEATLAS_INSTALL_DIR) { $env:CODEATLAS_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "CodeAtlas" }

if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    throw "GitHub CLI (gh) is required. Install it, then re-run this script, or download directly from the Releases tab of $Repo."
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null

Write-Host "Downloading codeatlas-cli-windows-x64.exe ($Version)..."
gh release download $Version --repo $Repo --pattern "codeatlas-cli-windows-x64.exe" --dir $InstallDir --clobber
$CliDest = Join-Path $InstallDir "codeatlas.exe"
Move-Item (Join-Path $InstallDir "codeatlas-cli-windows-x64.exe") $CliDest -Force

if ($env:CODEATLAS_DESKTOP -eq "1") {
    Write-Host "Downloading codeatlas-desktop.exe ($Version)..."
    gh release download $Version --repo $Repo --pattern "codeatlas-desktop.exe" --dir $InstallDir --clobber
}

if ($env:CODEATLAS_MSI -eq "1") {
    Write-Host "Downloading Windows .msi installer ($Version)..."
    gh release download $Version --repo $Repo --pattern "*.msi" --dir $InstallDir --clobber
}

$UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
if (-not ($UserPath -split ";" | Where-Object { $_ -eq $InstallDir })) {
    $NewPath = if ($UserPath) { "$UserPath;$InstallDir" } else { $InstallDir }
    [Environment]::SetEnvironmentVariable("Path", $NewPath, "User")
    $env:Path = "$env:Path;$InstallDir"
    Write-Host "Added $InstallDir to your User PATH (restart open terminals to use 'codeatlas')."
}

Write-Host "Installed CodeAtlas CLI to $CliDest"
& $CliDest --version
