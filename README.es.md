# <img src="docs/img/logo.svg" width="36" align="absmiddle" alt=""> FTC FieldOps

**El Ready Handoff, en la pantalla de todos.** Cuando las cuatro estaciones están listas, el FTAA da un toque, y el Head Referee y el FTA lo ven. FieldOps es una herramienta no oficial para eventos de *FIRST*® Tech Challenge. Corre en una laptop de tu evento, no en la nube.

**[Abre la demo](https://joaquinrog.github.io/ftc-fieldops/?lang=es)** · [Pruébalo en tu laptop](#pruébalo-en-tu-laptop) · [Úsalo en tu evento](#úsalo-en-tu-evento) · [Cuéntanos cómo te fue](https://github.com/joaquinrog/ftc-fieldops/issues/new?template=event_report.yml) · [English](README.md)

![El FTAA termina la última estación y toca Handoff a HR; el celular del Head Referee y la pantalla del FTA cambian al instante](docs/img/es/handoff.gif)

Lo usamos en cinco regionales de México en la temporada 2026-2027.

## Un MATCH, paso a paso

| Paso | Quién | En FieldOps |
| --- | --- | --- |
| Reset del FIELD | [Field Supervisor](https://ftc-resources.firstinspires.org/ftc/volunteer/field-supervisor) | Marca los cinco pasos de la Field Reset Guide (A–E), o todos con un toque |
| Preparación | FTAA | Revisa cables, LEDs de los Hubs, precarga y Driver Station en las cuatro estaciones; reporta un ISSUE, con fotos |
| **Ready Handoff** | FTAA o [FTA](https://ftc-resources.firstinspires.org/ftc/volunteer/first-technical-advisor) | Junto con la señal acordada, un toque: el FIELD ya es del Head Referee |
| MATCH | [Head Referee](https://ftc-resources.firstinspires.org/ftc/volunteer/head-referee) | Ve que el FIELD es suyo y, al terminar, avisa con un toque que ya pueden recoger los robots |
| Todo el evento | FTA | Cada FIELD en una pantalla: quién lo tiene, qué falta, los ISSUEs abiertos y qué ha pasado |

| FTAA | Head Referee |
| --- | --- |
| <img src="docs/img/es/ftaa.png" width="300" alt="El celular del FTAA: cuatro estaciones, a BLUE 2 le falta revisar la Driver Station"> | <img src="docs/img/es/hr.png" width="300" alt="El celular del Head Referee: HR tiene el FIELD, y el botón MATCH terminado"> |

El [CSA](https://ftc-resources.firstinspires.org/ftc/volunteer/control-system-advisor) agrega notas a los ISSUEs, y un monitor en cada FIELD muestra su estado. Cada persona entra con su propio QR, en español o en inglés. Todos los equipos de estas imágenes son ficticios.

## Cómo sigue las guías oficiales

La [Field Operations Guide](https://ftc-resources.firstinspires.org/ftc/event/field-ops-guide) (26-27.2, p. 15) lo llama *field ownership*. El FTA, o quien designe, tiene el FIELD hasta que le da al Head Referee «a clear, unambiguous signal (such as a thumbs-up)», una señal clara como el pulgar arriba: el Ready Handoff. FieldOps no reemplaza esa señal. La registra y le muestra a todos de quién es el FIELD.

| En FieldOps | Sale de |
| --- | --- |
| De quién es cada FIELD, el handoff y pedir el FIELD de regreso | Field Operations Guide, «FTA & Head Referee Workflow» |
| Las cuatro revisiones por estación | Field Operations Guide, «Pre-Match Set Up» y «Driver Station Readiness» |
| Reset del FIELD A–E | [Field Reset Guide](https://ftc-resources.firstinspires.org/ftc/event/field-reset) |
| El descanso de 5 minutos de un equipo en Qualification (T406) y el FIELD de los MATCHES de playoffs | [Competition Manual](https://ftc-resources.firstinspires.org/ftc/game/manual) |

## Nuevo en la 0.2.0: en qué se va el tiempo de cada ciclo

La pantalla del FTA divide el ciclo en Revisión, Reset, Entrada, Checklist y Arranque, compara cada parte con el horario del evento y dice qué falta. Solo lo ve el FTA.

![La pantalla del FTA: las cinco partes del ciclo, lo que falta en cada estación y un ISSUE abierto en BLUE 2](docs/img/es/fta.png)

Lo probamos en un simulacro con FTC Live v8.1.0 y **todavía no se usa en un evento**. [Cómo funciona](docs/cycle.es.md).

## Lo que nunca hace

- **No controla el evento.** Nunca inicia, detiene ni retiene un MATCH, y no es un interlock.
- **No escribe en FTC Live ni en Nexus.** Las dos conexiones son opcionales y de solo lectura.
- **No decide nada oficial:** ni inspección, marcadores, penalties, ARENA FAULTS o replays.
- **No manda tus registros a ningún lado.** Los checklists, los ISSUEs y las fotos se quedan en tu laptop. Con Nexus encendido, le pregunta a Nexus por tu evento con tu clave de API, y nada más.
- **Si falla, el evento sigue** con la señal que acordaron, como dice la guía.

## Dónde encaja

| Herramienta | Para qué es | Con FieldOps |
| --- | --- | --- |
| FTC Live | Marcadores, horario, pantallas y el registro oficial | FieldOps lee qué MATCH está cargado y cuándo empieza y termina |
| FTA Notepad, en FTC Live | Notas de problemas de equipos y MATCHES | Síguelo usando. Un ISSUE en FieldOps sirve para dejar listo este MATCH |
| [Nexus](https://ftc.nexus) | La fila y llamar a los equipos | FieldOps lee la fila, el horario y a quién le falta inspección |

## Pruébalo en tu laptop

1. Descarga el paquete para tu sistema del [último release](https://github.com/joaquinrog/ftc-fieldops/releases/latest) y descomprímelo.
2. En esa carpeta, corre:

   ```sh
   ./fieldops try
   ```

   En Windows es `.\fieldops.exe try`. El programa no está firmado: [qué hacer si tu sistema lo detiene](docs/install.es.md#descargar).
3. Abre los enlaces que imprime. Prueba el FTAA y el Head Referee lado a lado.

Es un evento simulado que avanza solo. Solo acepta conexiones de tu laptop, y Ctrl+C lo detiene y borra sus datos.

## Úsalo en tu evento

Enséñaselo primero al Scorekeeper y al Technical Director. Para leer FTC Live, FieldOps comparte la red de scoring, y la [FTC Live Setup Guide](https://ftc-resources.firstinspires.org/ftc/event/scoring-setup) pide una dedicada. Si prefieren no compartirla, [usa otro router](docs/network.es.md#pregunta-primero).

Nosotros lo corremos en una segunda laptop, que también puede ser el servidor de respaldo de FTC Live.

- [Instálalo y prepara tu evento](docs/install.es.md)
- [Red, laptop de respaldo y qué hacer si falla la de scoring](docs/network.es.md)
- [Conecta FTC Live y Nexus](docs/sources.es.md)
- [Respaldos y operación manual](docs/operations.es.md)

## Quién lo hace

Joaquín Rosales, FTA en México, con lo que aprendimos en cinco regionales. Si lo pruebas, [cuéntanos cómo te fue](https://github.com/joaquinrog/ftc-fieldops/issues/new?template=event_report.yml): qué ayudó, qué estorbó y qué cambiarías.

También puedes [contribuir](CONTRIBUTING.md), leer [qué cambió](CHANGELOG.es.md) o [reportar un problema de seguridad](SECURITY.md). Licencia MIT; aquí están las [licencias de terceros](THIRD_PARTY_LICENSES.md).

*FIRST*®, *FIRST*® Tech Challenge, and FTC® are registered trademarks of *FIRST*® (www.firstinspires.org) which is not overseeing, involved with, or responsible for this activity, product, or service.
