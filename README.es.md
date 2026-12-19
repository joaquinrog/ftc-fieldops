# FTC FieldOps

FTC FieldOps es una app web local para los FIRST Technical Advisors en eventos de FIRST Tech Challenge. Registra la preparación técnica, el reset del FIELD y los ISSUEs en la LAN del evento, con datos opcionales de solo lectura de FTC Live y Nexus. [Read the English guide](README.md).

| Vista FTA | Teléfono del FTAA | Monitor del FIELD |
| --- | --- | --- |
| ![Vista FTA](docs/img/fta.png) | ![Teléfono del FTAA](docs/img/ftaa.png) | ![Monitor del FIELD](docs/img/monitor.png) |

<sub>Capturas con equipos ficticios.</sub>

## Qué es y qué no es

FieldOps lleva un registro local de las listas de verificación, el reset por MATCH, el Ready Handoff y los ISSUEs. El servidor usa Rust, Axum y SQLite. El binario incluye la interfaz web.

La preparación técnica registrada aquí no equivale al READY oficial. FieldOps nunca sustituye a FTC Live, Nexus ni la inspección oficial. Nunca inicia ni detiene MATCHES oficiales. Las integraciones son de solo lectura y la app no actúa como interlock. Si falla, el evento sigue con los sistemas oficiales.

Los datos externos sin confirmar se tratan como `UNKNOWN` y la salud de una fuente vencida se muestra como `STALE`, sin indicador verde. Una fuente deshabilitada aparece como `OFF` y un error puede aparecer como `ERROR`.

## Roles y rutas

| Rol | Ruta | Uso |
| --- | --- | --- |
| `FTA` | `/` | Administra eventos, FIELDs, perfiles y la operación técnica. |
| `FTAA` | `/t` | Aplica listas y registra ISSUEs en los FIELDs que tiene asignados. |
| `HR` | `/monitor` | El Head Referee registra señales locales del MATCH y la autorización para recoger robots. |
| `FIELD_SUPERVISOR` | `/fs` | Confirma el reset del FIELD por MATCH. |
| `CSA` | `/` | El Control System Advisor tiene permiso para registrar observaciones. |
| `VIEWER` | `/monitor`, `/monitor/{field}` | Vista de solo lectura. Usa la segunda ruta para un FIELD por su ID. |

Cada QR de perfil contiene una clave revocable, limitada al evento. La clave de operador da acceso como FTA.

## Instalación

Descarga el paquete para la laptop que va a correr el servidor desde el [último release](https://github.com/joaquinrog/ftc-fieldops/releases/latest): Linux x86_64 o arm64, macOS arm64 (Apple silicon) o Windows x86_64. Los paquetes se llaman `fieldops-VERSIÓN-TARGET`: `x86_64-unknown-linux-gnu` es Linux x86_64, `aarch64-unknown-linux-gnu` Linux arm64, `aarch64-apple-darwin` macOS y `x86_64-pc-windows-msvc` Windows. Compruébalo contra `SHA256SUMS` del mismo release (`sha256sum -c SHA256SUMS --ignore-missing`, o `Get-FileHash` en Windows) y descomprímelo. El paquete trae el binario `fieldops` (la interfaz web va dentro), `tools/event_setup.py`, `tools/sources.example.json`, la licencia y esta guía.

Los binarios no están firmados:
- **macOS:** la primera vez, corre `xattr -d com.apple.quarantine ./fieldops`, o en Finder dale clic derecho y elige Abrir.
- **Windows:** si SmartScreen lo detiene, elige «Más información» → «Ejecutar de todas formas». Permite el aviso del firewall solo para redes privadas.

También necesitas Python 3.10 o más reciente para `tools/event_setup.py`. Los binarios de Linux necesitan glibc 2.34 o más nuevo (Ubuntu 22.04, Debian 12, Fedora 35 o posteriores).

**Compilar desde el código:** Rust según `rust-toolchain.toml` y un compilador de C (SQLite va incluido). Desde la raíz del repositorio, corre `cargo build --release --locked`; el binario queda en `target/release/fieldops`.

## Configurarlo con un agente de código

Los pasos de arriba y el arranque rápido de abajo se hacen a mano. Si usas un agente de código que puede correr comandos en esta laptop (Claude Code, Codex, Gemini CLI o similar), puedes pegarle este prompt. El agente sigue esta misma guía; las reglas evitan que las llaves de acceso terminen en el chat, porque todo lo que el agente lee le llega a su proveedor de modelos.

```text
Instala FTC FieldOps en esta laptop para mi evento. Sigue las secciones
"Instalación" y "Arranque rápido para tu evento" del README.es.md de
https://github.com/joaquinrog/ftc-fieldops, con el último release.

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

## Arranque rápido para tu evento

Los comandos se corren desde la carpeta del paquete descomprimido. Si compilaste desde el código, córrelos desde la raíz del repositorio y usa `target/release/fieldops` en lugar de `./fieldops`. `./fieldops --help` muestra los comandos.

Para probarlo primero, usa `demo` en lugar de `real` en el paso 1, agrega `--mode demo` en el paso 2 y entra con `demo.operator-key` en el paso 3. Los datos de demo y los reales van en archivos separados.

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

2. Deja el servidor abierto. En otra terminal, usa el mismo directorio y origen, y sustituye el nombre y la zona horaria de ejemplo por los de tu evento. Usa un identificador de zona IANA.

   ```sh
   python3 tools/event_setup.py --dir "$DATA" --base "$BASE" \
     --event "Evento de ejemplo" --timezone "America/Mexico_City" \
     --default-roles
   ```

   `--event` y `--timezone` son obligatorios. `--default-roles` crea un perfil por rol: FTAA (todos los FIELDs), Head Referee, Field Supervisor, CSA y un monitor por FIELD. El nombre es opcional: sin nombre, el perfil se llama como su rol («Head Referee», «Head Referee 2»…). Para agregar más, usa `--person "[Nombre:]ROL[:FIELD]"`, por ejemplo `--person HR` o `--person "Ana:CSA"`. Un perfil `FTAA` con `*` en lugar del FIELD queda en todos los FIELDs. Un FTAA sin FIELD no puede hacer handoff: el comando avisa, y el FTA lo asigna en **Personas y QR** (cada FIELD tiene un solo FTAA; asignar uno reemplaza al anterior). Para un solo FIELD puedes omitir `--fields`; para varios, pasa cuántos (`--fields 3` crea FIELD 1 a FIELD 3) o sus nombres separados por comas. Cada nombre debe terminar en su número de FIELD de FTC Live. Las vistas se ajustan a cuántos FIELDs tenga el evento. El plan de playoffs usa las tablas del manual para uno o dos FIELDs; con tres o más no planea nada y espera a que FTC Live cargue cada MATCH en su FIELD. Los MATCHES que FTC Live manda con `field 0` (las finales) van a FIELD 1; en **Ajustes → MATCHES sin FIELD** se elige otro FIELD o «No asignar». Con un solo FIELD siempre van a ese. Volver a correr el comando reutiliza lo que ya existe.

3. Abre el origen en la laptop e inicia sesión con la clave de `real.operator-key`. Abre `qr-cards.html` desde el directorio privado y entrega cada tarjeta solo a su destinatario. Los dos archivos son privados y deben tener permisos 0600. Si se pierde una tarjeta, revoca el perfil desde la vista FTA.

## Idioma

La interfaz está en español y en inglés. Cada pantalla tiene el selector **ES | EN**; cada aparato recuerda su idioma y `?lang=en` en la URL lo fuerza. Los checklists predeterminados y los mensajes de error del servidor también se traducen. Las notas, los nombres y los checklists que edites se muestran tal como se escribieron.

## Configurar Nexus y FTC Live

Copia `tools/sources.example.json` a `$DATA/sources.json` y dale permisos 0600. Edita el archivo y cambia `enabled` a `true` para cada fuente que quieras usar. El servidor lee el archivo al arrancar. Reinicia entre MATCHES para aplicar cambios.

- **Nexus.** Configura `event_key` y pon en `key_file` la ruta absoluta de un archivo exclusivo para la clave, con permisos 0600. Usa un editor local para guardarla. Nunca pegues la clave en chats, logs ni comandos. El intervalo `poll_seconds` tiene un mínimo de 30 segundos.
- **FTC Live.** Configura `base_url` con el origen del servidor de scoring, sin barra final, y `event_code` con el código del evento. `schedule` habilita la lectura opcional del horario. Usa nombres de FIELD terminados en el número que envía FTC Live, como `FIELD 1`, y evita que dos eventos abiertos compartan ese número.

Con las fuentes deshabilitadas o sin el archivo puedes operar manualmente.

## Red del evento

Recomendamos una IP fija fuera del rango DHCP, acordada con quien administra la LAN. Conecta la laptop por cable cuando sea posible. Si cambia el origen, vuelve a generar las tarjetas. Limita la regla de firewall del puerto 8765 a la interfaz de la LAN del evento.

El origen HTTP con IP explícita hace que el servidor escuche solo en esa IP. El [ADR-002](docs/adr/ADR-002-lan-http-qr.md) acepta HTTP en una LAN aislada para conectar dispositivos sin instalar una CA en cada uno. HTTP carece de cifrado. Las claves son revocables y la app valida Host y Origin. Mantén la app fuera de redes públicas y de Internet.

## Respaldo y restauración

El servidor intenta crear un respaldo verificado de SQLite cada 15 minutos en `$DATA/backups/`. Para crear una copia a demanda en un destino privado nuevo, usa este comando.

```sh
./fieldops backup "$DATA" real "$DATA/copia.sqlite3"
```

Guarda también `real.operator-key` con permisos 0600. Las fotos quedan fuera de la base SQLite, pero cada respaldo en `$DATA/backups/` deja una copia en `$DATA/backups/photos/`: copiar la carpeta `backups/` completa a una USB se lleva todo. El comando `fieldops backup` solo copia la base; para ese caso copia `photos/` aparte.

Para restaurar, crea otro directorio 0700. Copia el respaldo como `real.sqlite3`, la clave correspondiente como `real.operator-key` y las fotos en `photos/`. Arranca en modo `real` con el directorio restaurado. Antes de cambiar la operación, comprueba que puedes entrar y que el evento, la revisión y las fotos esperadas están presentes. Conserva el directorio original. Si vuelves a una versión anterior, usa el respaldo previo a la actualización y su binario correspondiente.

## Operación manual

Si una fuente falla, el FTA o el FTAA asignado puede capturar el MATCH manualmente en FieldOps. Confirma la programación y el estado oficial en FTC Live y la fila en Nexus. Si FieldOps deja de responder, coordina verbalmente el reset, la preparación técnica y el handoff. El evento continúa con los sistemas oficiales.

## Lecciones de campo

- **ALLIANCES en FTC Live.** En Qualification llegaron como `team1/team2` y en playoffs como `seed/captain/pick1/pick2`. En ALLIANCES de dos equipos se observó `pick2 = -1`. Prueba un payload de playoffs antes del evento.
- **FIELD y estaciones.** En una final FTC Live mandó `field: 0`. Ese valor no identifica un FIELD real. También se observó `0` para una estación vacía. Exclúyelo de la lista de equipos.
- **MATCH activo.** En el ensayo de campo, `/matches/` devolvió Qualification. `/matches/active/` permitió recuperar los MATCHES cargados, incluso de playoffs, tras reiniciar.
- **Marcador tardío.** El scorekeeper muchas veces hace COMMIT o POST de un MATCH después de cargar el siguiente. FieldOps aplica esos estados al MATCH correcto, y el replay del MATCH cargado empieza de nuevo.
- **Fila en Nexus.** Avanza desde Q1 con el botón de queuing, sin saltos. Cambiar el estado de un MATCH posterior no cierra los anteriores. Los MATCHES pendientes desfasaron las estimaciones.

## Pruebas

Desde la raíz del repositorio. El CI corre todo menos las pruebas de navegador en Linux (x86_64 y arm64), macOS y Windows; las de navegador necesitan Playwright para Python y su Chromium.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
python3 tests/smoke_binary.py target/release/fieldops   # cualquier sistema
python3 tests/smoke.py                                   # Linux y macOS
python3 tests/test_i18n.py
python3 -m tests.test_ftcevents
python3 tests/ui.py          # navegador, servidor simulado
python3 tests/e2e_real.py    # navegador, binario real en modo demo
python3 tests/swipe.py       # navegador
```

## Contribuir y licencia

Las contribuciones son bienvenidas: lee [CONTRIBUTING.md](CONTRIBUTING.md). Los problemas de seguridad se reportan en privado, como dice [SECURITY.md](SECURITY.md).

MIT. Las licencias de terceros están en [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).

FTC FieldOps es un proyecto de la comunidad, no afiliado ni avalado por FIRST. FIRST®, FIRST Tech Challenge® y FTC® son marcas de FIRST.
