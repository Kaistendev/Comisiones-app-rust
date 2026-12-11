$ErrorActionPreference = "Stop"

$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path

Start-Process -FilePath "cargo" `
    -ArgumentList @("run", "-p", "servitec-server") `
    -WorkingDirectory $projectRoot

Start-Process -FilePath "cargo" `
    -ArgumentList @("run", "-p", "servitec-desktop") `
    -WorkingDirectory $projectRoot

Write-Host "Servidor y aplicación de escritorio iniciados en ventanas separadas."