# Despliegue y recuperación de ServiTec

## Arquitectura

PostgreSQL se instala y mantiene por separado. En el equipo anfitrión, la aplicación de escritorio configura la conexión y registra `servitec-server.exe` como servicio de Windows; el servicio inicia con Windows y sigue activo al cerrar la ventana. El anfitrión también puede usar la aplicación como estación. Las estaciones solo guardan la URL de la API y nunca reciben credenciales PostgreSQL.

La configuración del anfitrión se protege con DPAPI de Windows y se guarda en `%ProgramData%\ServiTec\server-config.dpapi`; la contraseña del administrador inicial se usa para crear el usuario y se elimina antes de persistir la configuración. Solo el servicio accede a PostgreSQL. No abras el puerto PostgreSQL (`5432` o el configurado) a las estaciones.

## Compilar e instalar en Windows

Requisitos de compilación: Rust estable compatible con la edición 2024, el CLI de Tauri 2 y las dependencias de compilación de MSI/NSIS. En los equipos de destino se requiere Windows y WebView2 Runtime. PostgreSQL debe instalarse por separado, estar iniciado y ser accesible desde el anfitrión.

Desde la raíz del repositorio, genera ambos instaladores con el script; primero compila el servidor y luego empaqueta la aplicación unificada:

```powershell
cargo install tauri-cli --version "^2.0" --locked
.\scripts\build-windows-installer.ps1
```

Los artefactos quedan en `target\release\bundle\msi` y `target\release\bundle\nsis`. El instalador incluye cliente, servidor y hooks de servicio; no instala PostgreSQL.

## Configurar el equipo anfitrión

1. Instala PostgreSQL por separado e inicia el servicio de base de datos. Reserva una IP local para el anfitrión o usa un nombre de equipo resoluble en la red.
2. Instala ServiTec y abre la aplicación. En el primer inicio selecciona **Configurar como anfitrión**. Si Windows no permite escribir en `%ProgramData%` o registrar el servicio, vuelve a ejecutar ServiTec como administrador.
3. Indica host/puerto PostgreSQL, nombre de la base y credenciales. La cuenta necesita `CREATEDB` si la base no existe y permisos para aplicar migraciones; una base existente nunca se elimina ni se recrea. Si la cuenta no puede crear bases, pide al administrador PostgreSQL que la cree y asigne los permisos requeridos, y vuelve a probar.
4. Define la dirección de escucha de la API, normalmente `0.0.0.0:8080` en una LAN privada. El asistente prueba PostgreSQL, crea la base solo si falta, aplica migraciones, crea el administrador inicial y registra/inicia el servicio. Usa una contraseña inicial única de al menos 12 caracteres.
5. Permite el puerto de API elegido en el firewall **solo para el perfil/red privada y los equipos necesarios**; el script `scripts\configurar-firewall.ps1` descrito en la sección siguiente lo hace por ti. No abras el puerto PostgreSQL. El asistente muestra la URL que deben usar las estaciones; comprueba `http://<anfitrión>:8080/api/v1/health` desde otro equipo.

En la pantalla de acceso del anfitrión puedes consultar estado, iniciar, detener, reiniciar o quitar el servicio. Quitar el servicio no elimina la configuración cifrada ni la base de datos. Administrar el servicio puede requerir permisos de administrador.

No expongas HTTP directamente a Internet ni a redes no confiables. Para esos casos publica la API detrás de TLS, configura certificados y limita el firewall; la conexión PostgreSQL debe seguir accesible únicamente desde el anfitrión.

## Firewall y acceso desde las estaciones

La aplicación no crea reglas de firewall por sí sola. En el equipo anfitrión, ejecuta desde la carpeta `comisiones-app` del repositorio:

```powershell
.\scripts\configurar-firewall.ps1
```

El script solicita elevación (UAC) si no se ejecuta como administrador, crea una regla de entrada TCP para el puerto de la API (por defecto `8080`) limitada al perfil de red **Privado** y muestra las direcciones IP locales con la URL que deben usar las estaciones (si aparecen adaptadores virtuales como VirtualBox o Hyper-V, usa la IP de la interfaz de tu red local). Si la regla ya existe, la reemplaza.

Parámetros opcionales:

| Parámetro | Uso |
|---|---|
| `-Port 8090` | Cambia el puerto de la regla (debe coincidir con la dirección de escucha configurada en el anfitrión). |
| `-RemoteAddress 192.168.0.0/24` | Restringe el acceso a una IP o subred concreta de estaciones. |
| `-PrivateInterface "Wi-Fi"` | Cambia esa interfaz de red al perfil Privado antes de crear la regla. |
| `-FirewallProfile Public` | Aplica la regla al perfil Público; si la red es pública, combínalo con `-RemoteAddress` para limitar el origen. |
| `-Remove` | Elimina la regla de firewall. |

Equivalente manual desde PowerShell como administrador:

```powershell
Set-NetConnectionProfile -InterfaceAlias "Wi-Fi" -NetworkCategory Private

New-NetFirewallRule -DisplayName "ServiTec API (TCP 8080)" `
  -Direction Inbound -Action Allow -Protocol TCP -LocalPort 8080 -Profile Private
```

Verificación:

```powershell
# En el anfitrión: la regla existe y el servidor escucha en todas las interfaces (0.0.0.0:8080)
netsh advfirewall firewall show rule name="ServiTec API (TCP 8080)"
netstat -ano | findstr :8080
```

```powershell
# Desde la estación: debe responder True y cargar el JSON de /api/v1/health
Test-NetConnection 192.168.0.194 -Port 8080
```

Si la estación muestra **«El servidor no respondió en 15 segundos»**, es el tiempo de espera del cliente al no poder alcanzar la API: revisa en este orden que el servicio `ServiTecServer` esté iniciado, que la regla de firewall exista, que la red del anfitrión esté en perfil Privado y que la URL de la estación use la IP del anfitrión (`127.0.0.1` solo apunta al propio equipo). Si desde la estación el `ping` al anfitrión falla, los equipos no están en la misma red o la red inalámbrica aísla clientes. Si el ping funciona pero el puerto no responde, además del Firewall de Windows revisa el firewall de un antivirus de terceros (por ejemplo Bitdefender): permite `servitec-server.exe` como conexión entrante en la red privada.

## Configurar las estaciones

Instala el mismo MSI o NSIS, abre ServiTec y selecciona **Conectar como estación**. Introduce la URL indicada en el anfitrión, por ejemplo `http://192.168.1.50:8080/api/v1`, y prueba la conexión. La URL se guarda en ese equipo; no introduzcas credenciales PostgreSQL. Si el anfitrión se apaga o su servicio se detiene, las estaciones pierden acceso hasta que vuelva a estar disponible.

La URL también puede cambiarse desde **Conexión al servidor** en el inicio de sesión. `127.0.0.1` solo apunta al mismo equipo; para una estación usa la IP o el nombre del anfitrión.

## Actualización, desinstalación y recuperación

Los hooks MSI/NSIS detienen y desregistran el servicio al desinstalar una versión, y lo vuelven a registrar/iniciar al actualizar cuando ya existe configuración. La desinstalación conserva `%ProgramData%\ServiTec` y PostgreSQL; no borres la base al actualizar o retirar ServiTec. Si se quita la aplicación pero luego se reinstala en el mismo equipo, la configuración DPAPI puede reutilizarse en ese equipo.

Si una actualización no logra reiniciar el servicio, abre ServiTec como administrador y usa **Instalar / iniciar** o **Reiniciar**; revisa la disponibilidad de PostgreSQL, el bind y el firewall. Si se dañó o cambió la configuración protegida, no edites el archivo DPAPI: vuelve a configurar el anfitrión. La base de datos permanece intacta y debe respaldarse antes de cambios de versión.

## Desarrollo manual e integración

`.env.example` es para desarrollo o para ejecutar el servidor manualmente desde el código. Copia el archivo a `.env` y sustituye los valores antes de iniciar; nunca lo uses para distribuir credenciales ni guardes secretos en el cliente.

```powershell
cargo run -p servitec-server
```

Para iniciar la UI Tauri en desarrollo, abre el servidor y el escritorio en terminales separadas; no hace falta compilar el servidor en release:

```powershell
cargo run -p servitec-server
cargo run -p servitec-desktop
```

El ejecutable del servidor solo se incluye en el paquete al generar instaladores: el script aplica `tauri.bundle.conf.json`, que añade `target\release\servitec-server.exe` como recurso. Si ejecutas `cargo tauri build` directamente, ese recurso no se incluye.

Para probar el flujo API con PostgreSQL, completa `DATABASE_URL` en `.env` y ejecuta desde la raíz:

```powershell
cargo test -p servitec-server --test api_flow
```

Las pruebas crean un esquema temporal aleatorio y lo eliminan al terminar; usa una base de pruebas, no producción. Las pruebas PostgreSQL de aprovisionamiento permanecen ignoradas por defecto y requieren un servidor de pruebas: define `SERVITEC_PROVISIONING_TEST_HOST`, `_PORT`, `_USER` y `_PASSWORD` para creación/idempotencia y credenciales inválidas. Para el caso de permisos, define también `SERVITEC_PROVISIONING_RESTRICTED_HOST`, `_PORT`, `_USER` y `_PASSWORD` con una cuenta sin `CREATEDB`, y ejecuta los tests ignorados explícitamente.

## Respaldo

El script `scripts/backup-postgres.ps1` crea un archivo PostgreSQL de formato custom, lo valida con `pg_restore --list` y solo publica el archivo final tras completar correctamente ambas operaciones. Requiere `DATABASE_URL` y deja los respaldos en `backups` por defecto; esa carpeta está excluida de Git.

```powershell
$env:DATABASE_URL = "postgres://usuario:clave@servidor:5432/servitec"
.\scripts\backup-postgres.ps1
```

Para automatizarlo, programa el script bajo una cuenta restringida que tenga acceso a PostgreSQL y define `DATABASE_URL` de forma segura. Aplica una política de retención y almacena copias fuera del anfitrión.

## Restauración

Restaura primero en una base vacía, preferiblemente en un entorno aislado. La herramienta verifica el archivo y rechaza destinos que ya tengan tablas de usuario; no modifica una base existente.

```powershell
$restoreUrl = "postgres://usuario:clave@servidor:5432/servitec_recuperacion"
.\scripts\restore-postgres.ps1 `
  -BackupPath ".\backups\servitec-20261211-090000.dump" `
  -TargetDatabaseUrl $restoreUrl `
  -IUnderstandTargetDatabaseMustBeEmpty
```

Después de una restauración de ensayo, configura ServiTec contra la base recuperada y comprueba `/api/v1/health`, el inicio de sesión y los datos antes de considerar válido el respaldo. Mantén intacta la base original hasta completar esas verificaciones.