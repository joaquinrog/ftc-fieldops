# Cambios

Aquí están los cambios importantes. [Read in English](CHANGELOG.md). Las versiones siguen [Semantic Versioning](https://semver.org/); mientras sea 0.x, la API y el formato de los datos pueden cambiar entre versiones menores.

## [Sin publicar]

## [0.2.0] - 2027-01-01

### Agregado
- **`fieldops try`**: un evento simulado con un comando, sin Python ni llaves que copiar. Avanza solo, solo acepta conexiones de tu laptop, imprime los enlaces de cinco pantallas y borra sus datos al detenerse.
- **Una demo en la web**, con las pantallas del FTAA, del Head Referee y del FTA lado a lado. Corre en tu navegador: lo que haces ahí no se manda ni se guarda.
- **Ritmo del ciclo**, solo para el FTA. Su pantalla divide el tiempo de un START al siguiente en Revisión, Reset, Entrada, Checklist y Arranque, compara cada parte con el horario del evento y dice qué falta y a quién preguntarle. Una parte que se pasa de su meta se pone en rojo, con cuánto y cuántas veces ha pasado hoy. Suena una vez por MATCH, si el sonido está encendido, solo cuando el START esperado pasa de 3 minutos tarde.
- Cuenta el descanso de T406 en Qualification: mientras un equipo del siguiente MATCH sigue en sus 5 minutos desde que se publicó su último marcador, la pantalla muestra cuánto falta, y Reset, Entrada, Checklist y Arranque no van tarde.
- «Equipos en cancha», un toque en la tablet del FTAA que cierra la Entrada. La primera revisión de una estación también la cierra.
- El reporte trae el ritmo por MATCH, las sumas por parte, las razones que marcó el FTA y un CSV.
- Sin Nexus, la hora programada del siguiente MATCH sale de FTC Live antes de que se cargue. Cuesta una consulta por cada MATCH sin hora, y ninguna cuando quedan menos de 10 de las 30 permitidas cada 5 minutos.
- API: `GET /api/v1/cycle/{id}` (solo FTA) y las acciones `teams_in` y `delay_reason`.

### Cambiado
- La interfaz arranca en el idioma del navegador, español o inglés. Antes, la primera visita siempre salía en español.
- Los mensajes de `fieldops` y `event_setup.py`, y las tarjetas QR impresas, están en inglés y español.
- Todos los documentos públicos están en inglés y español. El README es más corto; la instalación, la red, las fuentes, los respaldos y el ciclo tienen su propia página en `docs/`, incluida en los paquetes.
- La guía de red tiene una sección de la laptop de respaldo: el servidor de respaldo de FTC Live y FieldOps en la misma máquina, ensayado con FTC Live v8.1.0.
- Los avisos de ciclo largo, handoff lento y turno largo del Head Referee se mandan solo al FTA, y solo cuando el ciclo no se puede medir: sin horario o sin FTC Live.

### Quitado
- «Estación equivocada…» en la tablet del FTAA, con su barra en el monitor del FIELD y su aviso al FTA. En FTC un equipo tiene asignada una ALLIANCE AREA, no un lugar dentro de ella (Competition Manual TU09, 10.3.2). En la API ya no están `move_to` ni las marcas `WRONG_STATION` y `CLEAR_WRONG`; los eventos guardados con ellas se siguen abriendo.

### Corregido
- Al reconectar justo después de un ABORT, con el siguiente MATCH ya cargado, FieldOps se pasaba a ese siguiente MATCH. Ahora regresa al abortado.
- Cuando un MATCH abortado vuelve a arrancar, FTC Live regresa al siguiente MATCH que ya estaba cargado sin mandar aviso, y FieldOps nunca lo mostraba. Ahora vuelve con su checklist.
- Un error en `sources.json` apagaba todas las fuentes sin decir por qué. Ahora un error en una sección detiene solo esa fuente, y su estado dice qué está mal. Si el archivo no es JSON válido, se detienen las dos y dicen la línea. Si no es un objeto, las dos lo avisan.
- Un marcador que cambia después de publicarse ya no se rechaza; el MATCH sigue publicado.
- Al perder la conexión con FTC Live con un MATCH en juego y el siguiente cargado, FieldOps creaba otra vez los dos MATCHES: el checklist y el reset del FIELD del siguiente empezaban de cero. Ahora los dos conservan sus datos, y un MATCH que se perdió sin conexión se agrega detrás del cargado.
- Un MATCH que FTC Live vuelve a arrancar recibe la hora de su nuevo START aunque su ABORT se haya perdido sin conexión y el siguiente MATCH esté cargado.
- «MATCH terminado» en el celular del Head Referee (y la acción `match_end`) termina el MATCH en juego. Con el siguiente MATCH ya cargado, dejaba abierto el que estaba en juego hasta que FTC Live lo publicaba.
- Un MATCH ya jugado decía «LISTO PARA HANDOFF» desde que se liberaban los robots hasta que se cargaba el siguiente; con un FIELD, siempre. Ahora solo dice quién tiene el FIELD.
- En el celular, los números de equipo ya no se salen de la tarjeta del Head Referee, y la etiqueta «A tiempo» recuperó su margen.

## [0.1.1] - 2026-12-19

### Corregido
- Un FTAA creado en Personas y QR no tenía FIELD: la tablet le mostraba FIELD 1 y lo dejaba revisar robots, y el handoff fallaba con «Acción fuera de tu rol». Ahora Personas y QR asigna FIELDs al FTAA al crearlo y en la lista de personas, la tablet de un FTAA sin FIELD lo dice, el servidor contesta «No estás asignado a este FIELD» y `event_setup.py` avisa de un FTAA sin FIELD. El QR de una persona nueva se abre justo después de «Crear y mostrar QR».
- El FTAA puede entregar el MATCH nuevo cuando el Head Referee se quedó con el FIELD al terminar el anterior (sin «robots liberados»). Antes, la tablet escondía «Handoff a HR» y el servidor contestaba 409, así que el FTAA tenía que recuperar el FIELD primero. El handoff se permite solo cuando el MATCH entregado ya terminó (finalizado, publicado, confirmado o abortado en FTC Live, o arrancado hace más de lo que dura un MATCH); la bitácora registra una nota de OVERRIDE. La vista agrega `hr_previous_match`.

## [0.1.0] - 2026-12-11

Primera versión pública. FTC FieldOps se usó en dos regionales de FIRST Tech Challenge en México antes de esta versión.

### Agregado
- Servidor local (Rust, Axum, SQLite) con la interfaz web dentro de un solo binario, para Linux (x86_64, arm64), macOS (arm64) y Windows (x86_64).
- Roles con llaves QR revocables: FTA, FTAA, Head Referee, Field Supervisor, CSA y monitores de solo lectura.
- Checklist de preparación técnica por MATCH («Ready Check»), reset del FIELD A–E, Ready Handoff e ISSUEs con fotos.
- Uno o más FIELDs; plan de playoffs con las tablas del manual del juego para uno o dos FIELDs.
- Datos opcionales de solo lectura de FTC Live (carga y estado del MATCH, Test Matches) y Nexus (fila, inspección, horario).
- Interfaz en español e inglés, que se cambia en cada aparato.
- Respaldos verificados de SQLite cada 15 minutos, y el comando `fieldops backup`.
- `tools/event_setup.py` para crear el evento, los FIELDs, los perfiles y las tarjetas QR imprimibles.
- Configuración a mano o con un agente de código: el README trae un prompt con reglas para que las llaves de acceso no lleguen al chat. `fieldops --help` muestra los comandos.

### Corregido
- Un COMMIT o POST de FTC Live que llega después de cargar el siguiente MATCH ahora actualiza el MATCH correcto; antes se perdía. El replay del MATCH cargado empieza de nuevo.

[Sin publicar]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/joaquinrog/ftc-fieldops/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/joaquinrog/ftc-fieldops/releases/tag/v0.1.0
