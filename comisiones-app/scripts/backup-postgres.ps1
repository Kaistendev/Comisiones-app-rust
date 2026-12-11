param(
    [string]$DatabaseUrl = $env:DATABASE_URL,
    [string]$BackupDirectory = (Join-Path $PSScriptRoot "..\backups")
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($DatabaseUrl)) {
    throw "Defina DATABASE_URL antes de crear el respaldo."
}

$pgDump = Get-Command "pg_dump" -ErrorAction SilentlyContinue
$pgRestore = Get-Command "pg_restore" -ErrorAction SilentlyContinue
if (-not $pgDump -or -not $pgRestore) {
    throw "No se encontraron pg_dump y pg_restore en PATH. Instale las herramientas cliente de PostgreSQL."
}

New-Item -ItemType Directory -Force -Path $BackupDirectory | Out-Null
$resolvedDirectory = (Resolve-Path -LiteralPath $BackupDirectory).Path
$timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
$backupPath = Join-Path $resolvedDirectory "servitec-$timestamp.dump"
$partialPath = "$backupPath.partial"

try {
    & $pgDump.Source "--dbname=$DatabaseUrl" --format=custom --no-owner --no-acl "--file=$partialPath"
    if ($LASTEXITCODE -ne 0) {
        throw "pg_dump terminó con código $LASTEXITCODE."
    }

    & $pgRestore.Source --list $partialPath | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "El respaldo generado no pudo verificarse con pg_restore --list."
    }

    Move-Item -LiteralPath $partialPath -Destination $backupPath
    Write-Output $backupPath
}
catch {
    Remove-Item -LiteralPath $partialPath -ErrorAction SilentlyContinue
    throw
}