param(
    [Parameter(Mandatory = $true)]
    [string]$BackupPath,
    [Parameter(Mandatory = $true)]
    [string]$TargetDatabaseUrl,
    [switch]$IUnderstandTargetDatabaseMustBeEmpty
)

$ErrorActionPreference = "Stop"

if (-not $IUnderstandTargetDatabaseMustBeEmpty) {
    throw "La restauración solo se permite a una base vacía. Confirme usando -IUnderstandTargetDatabaseMustBeEmpty."
}

$resolvedBackup = (Resolve-Path -LiteralPath $BackupPath).Path
$pgRestore = Get-Command "pg_restore" -ErrorAction SilentlyContinue
$psql = Get-Command "psql" -ErrorAction SilentlyContinue
if (-not $pgRestore -or -not $psql) {
    throw "No se encontraron pg_restore y psql en PATH. Instale las herramientas cliente de PostgreSQL."
}

& $pgRestore.Source --list $resolvedBackup | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "El archivo no es un respaldo válido de pg_restore."
}

$emptyDatabaseCheck = "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_schema NOT IN ('pg_catalog', 'information_schema') AND table_type = 'BASE TABLE');"
$hasTables = & $psql.Source "--dbname=$TargetDatabaseUrl" --tuples-only --no-align "--command=$emptyDatabaseCheck"
if ($LASTEXITCODE -ne 0) {
    throw "No se pudo comprobar la base destino. Verifique la conexión y los permisos."
}
if ($hasTables.Trim() -ne "f") {
    throw "La base destino no está vacía; no se inició la restauración."
}

& $pgRestore.Source --exit-on-error --no-owner --no-acl "--dbname=$TargetDatabaseUrl" $resolvedBackup
if ($LASTEXITCODE -ne 0) {
    throw "pg_restore terminó con código $LASTEXITCODE. Revise la base destino antes de reintentar."
}

Write-Output "Restauración completada en la base destino vacía."