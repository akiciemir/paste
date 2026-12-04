#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'paste'),
    [switch]$KeepData
)

$ErrorActionPreference = 'Stop'

Get-Process paste -ErrorAction SilentlyContinue | Stop-Process -Force -PassThru | Wait-Process -Timeout 5 -ErrorAction SilentlyContinue

Remove-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'paste' -ErrorAction SilentlyContinue
Remove-Item (Join-Path ([Environment]::GetFolderPath('Programs')) 'Paste.lnk') -Force -ErrorAction SilentlyContinue

Remove-Item -Recurse -Force $InstallDir -ErrorAction SilentlyContinue
if (-not $KeepData) {
    Remove-Item -Recurse -Force (Join-Path $env:USERPROFILE '.config\aea\.paste') -ErrorAction SilentlyContinue
}

Write-Host 'Paste removed.'
