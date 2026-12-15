<#
.SYNOPSIS
    Permite el acceso de las estaciones a la API de ServiTec en el equipo anfitrión.

.DESCRIPTION
    Crea una regla de entrada en el Firewall de Windows para el puerto TCP de la API
    (por defecto 8080) y, opcionalmente, cambia la interfaz de red indicada al perfil
    Privado. Si el script no se ejecuta como administrador, se relanza a sí mismo
    solicitando elevación (UAC).

.PARAMETER Port
    Puerto TCP de la API. Por defecto 8080.

.PARAMETER RuleName
    Nombre de la regla de firewall. Por defecto "ServiTec API (TCP <puerto>)".

.PARAMETER FirewallProfile
    Perfil de red al que aplica la regla: Private (por defecto), Public, Domain o Any.

.PARAMETER RemoteAddress
    Dirección IP o subred de las estaciones autorizadas (por ejemplo 192.168.0.0/24).
    Si se omite, la regla permite cualquier origen dentro del perfil elegido.

.PARAMETER PrivateInterface
    Alias de la interfaz de red que se cambiará a perfil Privado (por ejemplo "Wi-Fi").
    Es opcional.

.PARAMETER Remove
    Elimina la regla de firewall en lugar de crearla.

.EXAMPLE
    .\scripts\configurar-firewall.ps1
    Crea la regla para el puerto 8080 en el perfil Private.

.EXAMPLE
    .\scripts\configurar-firewall.ps1 -Port 8090 -RemoteAddress 192.168.0.0/24 -PrivateInterface "Wi-Fi"
    Permite solo la subred local en el puerto 8090 y marca la red Wi-Fi como privada.

.EXAMPLE
    .\scripts\configurar-firewall.ps1 -Remove
    Elimina la regla creada para el puerto 8080.
#>
param(
    [ValidateRange(1, 65535)]
    [int]$Port = 8080,
    [string]$RuleName = "",
    [ValidateSet("Private", "Public", "Domain", "Any")]
    [string]$FirewallProfile = "Private",
    [string]$RemoteAddress = "",
    [string]$PrivateInterface = "",
    [switch]$Remove
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($RuleName)) {
    $RuleName = "ServiTec API (TCP $Port)"
}

$currentPrincipal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $currentPrincipal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $elevatedArgs = @(
        "-NoProfile",
        "-ExecutionPolicy", "Bypass",
        "-File", "`"$PSCommandPath`"",
        "-Port", "$Port",
        "-RuleName", "`"$RuleName`"",
        "-FirewallProfile", "$FirewallProfile"
    )
    if (-not [string]::IsNullOrWhiteSpace($RemoteAddress)) {
        $elevatedArgs += @("-RemoteAddress", "`"$RemoteAddress`"")
    }
    if (-not [string]::IsNullOrWhiteSpace($PrivateInterface)) {
        $elevatedArgs += @("-PrivateInterface", "`"$PrivateInterface`"")
    }
    if ($Remove) {
        $elevatedArgs += "-Remove"
    }

    Write-Host "Se requieren permisos de administrador. Abriendo PowerShell elevado (acepte el aviso de UAC)..."
    Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList $elevatedArgs
    return
}

if (-not [string]::IsNullOrWhiteSpace($PrivateInterface)) {
    Set-NetConnectionProfile -InterfaceAlias $PrivateInterface -NetworkCategory Private
    Write-Host "Red '$PrivateInterface' configurada como perfil Privado."
}

if ($Remove) {
    $existing = Get-NetFirewallRule -DisplayName $RuleName -ErrorAction SilentlyContinue
    if (-not $existing) {
        Write-Host "No existe la regla '$RuleName'; no hay nada que eliminar."
        return
    }
    $existing | Remove-NetFirewallRule
    Write-Host "Regla eliminada: $RuleName"
    return
}

Get-NetFirewallRule -DisplayName $RuleName -ErrorAction SilentlyContinue | Remove-NetFirewallRule

$ruleParameters = @{
    DisplayName = $RuleName
    Description = "Permite a las estaciones de ServiTec conectar con la API local."
    Direction = "Inbound"
    Action = "Allow"
    Protocol = "TCP"
    LocalPort = $Port
    Profile = $FirewallProfile
    Enabled = "True"
}
if (-not [string]::IsNullOrWhiteSpace($RemoteAddress)) {
    $ruleParameters["RemoteAddress"] = $RemoteAddress
}

New-NetFirewallRule @ruleParameters | Out-Null

Write-Host "Regla de firewall creada: $RuleName"
Write-Host "  Puerto TCP: $Port"
Write-Host "  Perfil: $FirewallProfile"
if ([string]::IsNullOrWhiteSpace($RemoteAddress)) {
    Write-Host "  Origen: cualquier equipo dentro del perfil seleccionado"
} else {
    Write-Host "  Origen: $RemoteAddress"
}

$listen = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if (-not $listen) {
    Write-Host "Aviso: el servidor no está escuchando en el puerto $Port. Inicie el servicio ServiTecServer e inténtelo de nuevo."
} else {
    $addresses = $listen | Select-Object -ExpandProperty LocalAddress -Unique
    Write-Host "El servidor está escuchando en: $($addresses -join ', ')"
    if (($addresses -contains "127.0.0.1") -and ($addresses -notcontains "0.0.0.0")) {
        Write-Host "Aviso: la API solo escucha en localhost; configure el anfitrión con 0.0.0.0:$Port para aceptar estaciones."
    }
    $lanAddresses = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object {
            $_.IPAddress -notlike "127.*" -and
            $_.IPAddress -notlike "169.254.*" -and
            $_.IPAddress -ne "0.0.0.0"
        } | Select-Object -ExpandProperty IPAddress -Unique
    foreach ($address in $lanAddresses) {
        Write-Host "URL para estaciones por esta interfaz: http://${address}:$Port/api/v1"
    }
}

Write-Host ""
Write-Host "Prueba desde la estación: Test-NetConnection <IP-del-anfitrión> -Port $Port"
