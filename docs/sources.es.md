# Conectar FTC Live y Nexus

Los dos son opcionales y de solo lectura. Sin ellos, el FTAA o el FTA captura cada MATCH a mano. [Read in English](sources.md).

## Configurarlos

Copia `tools/sources.example.json` a `$DATA/sources.json` y dale permisos 0600. Edita el archivo y cambia `enabled` a `true` para cada fuente que quieras usar. El servidor lee el archivo al arrancar. Reinicia entre MATCHES para aplicar cambios.

- **Nexus.** Configura `event_key` y pon en `key_file` la ruta absoluta de un archivo exclusivo para la clave, con permisos 0600. Usa un editor local para guardarla. Nunca pegues la clave en chats, logs ni comandos. El intervalo `poll_seconds` tiene un mínimo de 30 segundos.
- **FTC Live.** Configura `base_url` con el origen del servidor de scoring, sin barra final, y `event_code` con el código del evento. `schedule` habilita la lectura opcional del horario. Usa nombres de FIELD terminados en el número que envía FTC Live, como `FIELD 1`, y evita que dos eventos abiertos compartan ese número.

Con las fuentes deshabilitadas o sin el archivo puedes operar manualmente.

## Lo que vimos en eventos reales

- **ALLIANCES en FTC Live.** En Qualification llegaron como `team1/team2` y en playoffs como `seed/captain/pick1/pick2`. En ALLIANCES de dos equipos se observó `pick2 = -1`. Prueba un payload de playoffs antes del evento.
- **FIELD y estaciones.** En una final FTC Live mandó `field: 0`. Ese valor no identifica un FIELD real. También se observó `0` para una estación vacía. Exclúyelo de la lista de equipos.
- **MATCH activo.** En el ensayo de campo, `/matches/` devolvió Qualification. `/matches/active/` permitió recuperar los MATCHES cargados, incluso de playoffs, tras reiniciar. Con un MATCH en juego y el siguiente cargado, trae los dos: FieldOps conserva los checklists que ya tiene.
- **Marcador tardío.** El scorekeeper muchas veces hace COMMIT o POST de un MATCH después de cargar el siguiente. FieldOps aplica esos estados al MATCH correcto, y el replay del MATCH cargado empieza de nuevo.
- **Fila en Nexus.** Avanza desde Q1 con el botón de queuing, sin saltos. Cambiar el estado de un MATCH posterior no cierra los anteriores. Los MATCHES pendientes desfasaron las estimaciones.
