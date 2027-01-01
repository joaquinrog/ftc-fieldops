# Ritmo del ciclo

Nuevo en la 0.2.0. Ensayado con FTC Live v8.1.0 con uno y dos FIELDs; todavía sin usar en un evento. [Read in English](cycle.md).

## Las cinco partes

Con FTC Live conectado, la pantalla del FTA dice en vivo qué parte detiene el siguiente START. Un ciclo va del START de un MATCH al START del siguiente:

| Parte | Empieza con | Termina con | Quién |
| --- | --- | --- | --- |
| Revisión | Fin del MATCH | «MATCH terminado» del Head Referee o el marcador publicado, lo primero que llegue | Head Referee |
| Reset | FIELD libre | «FIELD reseteado» | Field Supervisor |
| Entrada | FIELD libre | «Equipos en cancha» o la primera revisión de una estación, lo que llegue primero | Queuing |
| Checklist | Equipos en cancha | Las cuatro estaciones listas | FTAA |
| Arranque | Todo listo | START | FTAA si falta el handoff; después, el Head Referee |

- **Las metas son para Qualification y salen del horario del evento:** Nexus, luego FTC Live y al final el de **Ajustes**. En práctica, playoffs, MATCHES fuera de orden y eventos sin horario solo hay tiempos. Con un FIELD, el ciclo planeado se reparte entre las partes; con dos o más, una parte va tarde solo si además amenaza el START planeado. El Arranque nunca va tarde antes de la hora programada del MATCH.
- **El rojo** dice cuánto se pasó una parte de su meta y cuántas veces ha pasado hoy. El FTA puede marcar la razón. Las partes llevan el nombre de una tarea, nunca de una persona.
- **La pantalla del FTA suena una vez por MATCH**, cuando el START estimado pasa de 3 minutos tarde. Tiene que estar abierta, sin silencio y con un toque previo: los navegadores lo piden.
- **T406:** en Qualification, cada equipo tiene 5 minutos desde que se publica el marcador de su MATCH anterior. Mientras tanto, Reset, Entrada, Checklist y Arranque no van tarde. Es un aviso, no un interlock.
- **Sin FTC Live dice «sin dato»**, nunca rojo.

Esto solo lo recibe el FTA. No llega al monitor del FIELD ni a los demás roles. El reporte lo suma por MATCH y lo exporta en CSV; vale lo que valgan los toques, así que revisa los datos antes de sacar conclusiones. Las reglas están en el [ADR-004](adr/ADR-004-cycle-pace.es.md).
