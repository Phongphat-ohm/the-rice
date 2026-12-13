# =============================================================================
# The Rice — One-Stop Windows Installer (Windows 10/11 / Windows Server)
# Usage (PowerShell):
#   irm https://raw.githubusercontent.com/Phongphat-ohm/the-rice/main/deploy/install.ps1 | iex
# =============================================================================
$ErrorActionPreference = "Stop"

$RepoUrl = if ($env:THE_RICE_REPO) { $env:THE_RICE_REPO } else { "https://github.com/Phongphat-ohm/the-rice.git" }
$InstallDir = if ($env:THE_RICE_DIR) { $env:THE_RICE_DIR } else { Join-Path $HOME "the-rice" }

Write-Host "==============================================================" -ForegroundColor Yellow
Write-Host "  The Rice — One-Stop Docker Server & Web Installer (Windows)" -ForegroundColor Yellow
Write-Host "==============================================================" -ForegroundColor Yellow

function Refresh-Path {
    $env:Path = [System.Environment]::GetEnvironmentVariable("Path", "Machine") + ";" +
                [System.Environment]::GetEnvironmentVariable("Path", "User")
}

function Ensure-WingetPackage {
    param([string]$CmdName, [string]$WingetId, [string]$FriendlyName)
    if (Get-Command $CmdName -ErrorAction SilentlyContinue) {
        Write-Host "[OK] $FriendlyName already installed." -ForegroundColor Green
        return
    }
    if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
        Write-Host "[!] Missing $FriendlyName and winget is unavailable. Please install $FriendlyName manually." -ForegroundColor Red
        exit 1
    }
    Write-Host "[*] Installing $FriendlyName via winget..." -ForegroundColor Cyan
    winget install --id $WingetId --exact --accept-source-agreements --accept-package-agreements
    Refresh-Path
}

Ensure-WingetPackage -CmdName "git" -WingetId "Git.Git" -FriendlyName "Git"
Ensure-WingetPackage -CmdName "node" -WingetId "OpenJS.NodeJS.LTS" -FriendlyName "Node.js LTS"
Ensure-WingetPackage -CmdName "docker" -WingetId "Docker.DockerDesktop" -FriendlyName "Docker Desktop"

if (-not (Get-Command pnpm -ErrorAction SilentlyContinue)) {
    Write-Host "[*] Installing pnpm..." -ForegroundColor Cyan
    corepack enable 2>$null
    if (-not (Get-Command pnpm -ErrorAction SilentlyContinue)) {
        npm install -g pnpm
    }
    Refresh-Path
}

if (Test-Path (Join-Path $InstallDir ".git")) {
    Write-Host "[*] Updating repository in $InstallDir..." -ForegroundColor Cyan
    git -C $InstallDir pull --ff-only
} else {
    Write-Host "[*] Cloning repository to $InstallDir..." -ForegroundColor Cyan
    git clone --depth 1 $RepoUrl $InstallDir
}

Set-Location $InstallDir
Write-Host "[*] Installing CLI dependencies..." -ForegroundColor Cyan
pnpm install

Write-Host ""
Write-Host "Launching The Rice Host Manager (pnpm host)..." -ForegroundColor Green
pnpm host
