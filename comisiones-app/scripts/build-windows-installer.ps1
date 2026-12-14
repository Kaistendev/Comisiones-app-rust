$ErrorActionPreference = 'Stop'

$repositoryRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
Push-Location $repositoryRoot
try {
    cargo build --package servitec-server --bin servitec-server --release
    if ($LASTEXITCODE -ne 0) {
        throw 'No se pudo compilar servitec-server.'
    }

    Push-Location (Join-Path $repositoryRoot 'apps\desktop\src-tauri')
    try {
        cargo tauri build --config tauri.bundle.conf.json
        if ($LASTEXITCODE -ne 0) {
            throw 'No se pudo generar el instalador MSI/NSIS.'
        }
    }
    finally {
        Pop-Location
    }
}
finally {
    Pop-Location
}