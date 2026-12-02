# Installs the latest mcr release binary on Windows. Usage:
#   irm https://raw.githubusercontent.com/SmilingBytes/merge-conflict-resolver/main/install.ps1 | iex
# Env: MCR_INSTALL_DIR (default %LOCALAPPDATA%\mcr\bin), MCR_VERSION (tag like v0.1.0, default latest)
$ErrorActionPreference = 'Stop'

$repo = 'SmilingBytes/merge-conflict-resolver'
$dir = if ($env:MCR_INSTALL_DIR) { $env:MCR_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'mcr\bin' }
$asset = 'mcr-x86_64-pc-windows-msvc.zip'  # x64 build also runs on Windows ARM via emulation
$url = if ($env:MCR_VERSION) { "https://github.com/$repo/releases/download/$env:MCR_VERSION/$asset" }
       else { "https://github.com/$repo/releases/latest/download/$asset" }

$zip = Join-Path ([IO.Path]::GetTempPath()) $asset
Write-Host "Downloading $url"
Invoke-WebRequest -Uri $url -OutFile $zip -UseBasicParsing
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Expand-Archive -Path $zip -DestinationPath $dir -Force
Remove-Item $zip
Write-Host "Installed mcr to $dir\mcr.exe"

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($userPath -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', "$userPath;$dir", 'User')
    Write-Host "Added $dir to your user PATH. Restart your terminal."
}
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Write-Host 'Note: mcr needs git on PATH at runtime.' }
