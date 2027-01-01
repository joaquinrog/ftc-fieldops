# Instalar FTC FieldOps

Para un evento real. Para conocerlo primero, corre `./fieldops try`: un evento simulado, sin configurar nada. [Read in English](install.md).

## Descargar

Descarga el paquete para la laptop que va a correr el servidor desde el [último release](https://github.com/joaquinrog/ftc-fieldops/releases/latest): Linux x86_64 o arm64, macOS arm64 (Apple silicon) o Windows x86_64. Los paquetes se llaman `fieldops-VERSIÓN-TARGET`: `x86_64-unknown-linux-gnu` es Linux x86_64, `aarch64-unknown-linux-gnu` Linux arm64, `aarch64-apple-darwin` macOS y `x86_64-pc-windows-msvc` Windows. Compara su SHA-256 con el de `SHA256SUMS` del mismo release (`sha256sum ARCHIVO` en Linux, `shasum -a 256 ARCHIVO` en macOS, `Get-FileHash ARCHIVO` en Windows) y descomprímelo. El paquete trae el binario `fieldops` (la interfaz web va dentro), `tools/event_setup.py`, `tools/sources.example.json`, la licencia y estas guías.

Los binarios no están firmados:
- **macOS:** la primera vez, corre `xattr -d com.apple.quarantine ./fieldops`, o en Finder dale clic derecho y elige Abrir.
- **Windows:** si SmartScreen lo detiene, elige «Más información» → «Ejecutar de todas formas». Permite el aviso del firewall solo para redes privadas.

También necesitas Python 3.10 o más reciente para `tools/event_setup.py`. Los binarios de Linux necesitan glibc 2.34 o más nuevo (Ubuntu 22.04, Debian 12, Fedora 35 o posteriores).

**Compilar desde el código:** Rust según `rust-toolchain.toml` y un compilador de C (SQLite va incluido). Desde la raíz del repositorio, corre `cargo build --release --locked`; el binario queda en `target/release/fieldops`.

## Arranque rápido para tu evento

Los comandos se corren desde la carpeta del paquete descomprimido. Si compilaste desde el código, córrelos desde la raíz del repositorio y usa `target/release/fieldops` en lugar de `./fieldops`. `./fieldops --help` muestra los comandos.

Antes de empezar, lee [Red y laptop de respaldo](network.es.md): qué laptop usar, a quién preguntarle y el firewall. Para practicar con tu propio evento, usa `demo` en lugar de `real` en el paso 1, agrega `--mode demo` en el paso 2 y entra con `demo.operator-key` en el paso 3. Los datos de demo y los reales van en archivos separados.

1. Elige un directorio privado nuevo y arranca el servidor. Sustituye `IP_DE_LA_LAPTOP` por la IP de la interfaz de la LAN del evento: el Wi-Fi o Ethernet conectado a la red del evento, no interfaces de Docker o VPN (`ip -4 addr` en Linux, `ipconfig getifaddr en0` en macOS, `ipconfig` en Windows). El servidor corre en primer plano; Ctrl+C lo detiene limpio.

   Linux y macOS:

   ```sh
   DATA="$HOME/fieldops-data"
   BASE="http://IP_DE_LA_LAPTOP:8765"
   install -d -m 0700 "$DATA"
   ./fieldops "$DATA" 8765 real "$BASE"
   ```

   Windows (PowerShell). Guarda los datos dentro de tu carpeta de usuario (`%USERPROFILE%`): Windows no usa los permisos 0600/0700 de Linux y macOS, así que las llaves las protegen los permisos de esa carpeta. Las zonas horarias salen de los datos ICU que trae Windows 10 versión 1903 o posterior.

   ```powershell
   $DATA = "$env:USERPROFILE\fieldops-data"
   $BASE = "http://IP_DE_LA_LAPTOP:8765"
   .\fieldops.exe $DATA 8765 real $BASE
   ```

2. Deja el servidor abierto. En otra terminal, vuelve a definir `DATA` y `BASE` como en el paso 1, y sustituye el nombre y la zona horaria de ejemplo por los de tu evento. Usa un identificador de zona IANA.

   Linux y macOS:

   ```sh
   python3 tools/event_setup.py --dir "$DATA" --base "$BASE" \
     --event "Evento de ejemplo" --timezone "America/Mexico_City" \
     --default-roles
   ```

   Windows (PowerShell):

   ```powershell
   py -3 tools\event_setup.py --dir $DATA --base $BASE --event "Evento de ejemplo" --timezone "America/Mexico_City" --default-roles
   ```

   `--event` y `--timezone` son obligatorios. `--default-roles` crea un perfil por rol: FTAA (todos los FIELDs), Head Referee, Field Supervisor, CSA y un monitor por FIELD. El nombre es opcional: sin nombre, el perfil se llama como su rol («Head Referee», «Head Referee 2»…). Para agregar más, usa `--person "[Nombre:]ROL[:FIELD]"`, por ejemplo `--person HR` o `--person "Ana:CSA"`. Un perfil `FTAA` con `*` en lugar del FIELD queda en todos los FIELDs. Un FTAA sin FIELD no puede hacer handoff: el comando avisa, y el FTA lo asigna en **Personas y QR** (cada FIELD tiene un solo FTAA; asignar uno reemplaza al anterior). Para un solo FIELD puedes omitir `--fields`; para varios, pasa cuántos (`--fields 3` crea FIELD 1 a FIELD 3) o sus nombres separados por comas. Cada nombre debe terminar en su número de FIELD de FTC Live. Las vistas se ajustan a cuántos FIELDs tenga el evento. El plan de playoffs usa las tablas del manual para 4, 6 u 8 ALLIANCES con uno o dos FIELDs; en otro caso no planea nada y espera a que FTC Live cargue cada MATCH en su FIELD. También espera a FTC Live para la final que solo se juega si hace falta. Los MATCHES que FTC Live manda con `field 0` (las finales) van a FIELD 1; en **Ajustes → MATCHES sin FIELD** se elige otro FIELD o «No asignar». Con un solo FIELD van a ese. Volver a correr el comando reutiliza lo que ya existe.

3. Abre la dirección de `BASE` en el navegador de la laptop y entra con la clave de `real.operator-key`. Abre `qr-cards.html` desde el directorio privado y entrega cada tarjeta solo a su destinatario. Los dos archivos son privados y deben tener permisos 0600. Si se pierde una tarjeta, revoca el perfil desde la vista FTA.

Después: [conecta FTC Live y Nexus](sources.es.md), si el evento quiere, y ten a la mano [qué hacer si algo falla](operations.es.md).

## Roles y pantallas

| Rol | Ruta | Uso |
| --- | --- | --- |
| `FTA` | `/` | Administra eventos, FIELDs, perfiles y la operación técnica. |
| `FTAA` | `/t` | Revisa las cuatro estaciones, reporta ISSUEs y hace el Ready Handoff en sus FIELDs. |
| `HR` | `/monitor` | El Head Referee ve cuándo el FIELD es suyo y marca cuándo se pueden recoger los robots. |
| `FIELD_SUPERVISOR` | `/fs` | Confirma el reset del FIELD por MATCH. |
| `CSA` | `/` | El Control System Advisor agrega observaciones a los ISSUEs. |
| `VIEWER` | `/monitor`, `/monitor/{field}` | Vista de solo lectura. Usa la segunda ruta para un FIELD por su ID. |

Cada tarjeta trae una clave revocable para el evento, y la clave decide qué puede hacer esa persona. La clave de operador da acceso como FTA.

Solo el FTA es indispensable. Si el Head Referee prefiere no usar celular, el handoff funciona igual y el FTA puede tocar **Robots liberados**. Dos FTAAs en el mismo FIELD pueden usar la misma tarjeta en dos celulares.

## Idioma

La interfaz está en español y en inglés. Arranca en el idioma del navegador. Cada pantalla tiene el selector **ES | EN**; cada aparato recuerda su idioma y `?lang=en` en la URL lo fuerza. Los checklists predeterminados y los mensajes de error del servidor también se traducen. Las notas, los nombres y los checklists que edites se muestran tal como se escribieron.

## Configurarlo con un agente de código

Los pasos de arriba se hacen a mano. Si usas un agente de código que puede correr comandos en esta laptop (Claude Code, Codex, Gemini CLI o similar), puedes pegarle este prompt. El agente sigue esta misma página; las reglas evitan que las llaves de acceso terminen en el chat, porque todo lo que el agente lee le llega a su proveedor de modelos.

```text
Instala FTC FieldOps en esta laptop para mi evento. Sigue docs/install.es.md y
docs/network.es.md de https://github.com/joaquinrog/ftc-fieldops, con el último
release.

Primero pregúntame: el nombre del evento, su zona horaria IANA (por ejemplo
America/Mexico_City), cuántos FIELDs hay y si es un evento real o una demo.

Reglas:
- Descarga solo de la página de Releases de ese repositorio y comprueba el
  paquete contra SHA256SUMS. Si no coincide, detente y avísame.
- Guarda los datos en "fieldops-data" dentro de mi carpeta de usuario. Si ya
  existe, pregúntame antes de usarla; nunca la borres ni la sobrescribas.
- Nunca abras, imprimas, copies ni resumas *.operator-key ni qr-cards.html:
  tienen las llaves de acceso. Dame solo sus rutas.
- Pregúntame antes de usar sudo, cambiar el firewall o instalar algo.
- Busca la IP de esta laptop en la red del evento, muéstramela y espera mi OK
  antes de arrancar el servidor.
- Arranca el servidor de forma que siga corriendo cuando termines, y déjalo
  corriendo.
- Al final dime la URL que debo abrir, la ruta de qr-cards.html y cómo detener
  el servidor.
```

Después haz tú el paso 3 del arranque rápido: entra con la llave del operador y reparte las tarjetas.
