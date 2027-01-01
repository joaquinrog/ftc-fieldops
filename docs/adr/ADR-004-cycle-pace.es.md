# ADR-004 · Ritmo del ciclo: qué parte detiene el siguiente START

Fecha: 30-dic-2026 · Estado: aceptado (FTA del evento, plan de la v0.2.0)

## Contexto
El FTA veía que el evento iba tarde, pero no por qué. Los cuatro avisos de tiempo de la v0.1 tenían umbrales fijos y no decían a quién apurar. FTC Live da el ciclo completo en su reporte, sin partir lo que pasa entre el marcador y el siguiente START.

## Decisión
- **Cinco partes**, de un START al siguiente: Revisión, Reset, Entrada, Checklist y Arranque. Cada una responde solo por su propio tiempo; empezar tarde no la pone en rojo. Arranque cuenta desde la hora programada si todo quedó listo antes: esperar esa hora no es un atraso.
- **La meta es el plan del evento:** la hora programada de Nexus; si falta, la de FTC Live; al final, la de Ajustes. Sin plan no hay metas ni avisos, solo tiempos.
- **Con un FIELD** el plan menos el MATCH se reparte entre las partes. **Con dos o más**, mientras se juega en uno se prepara el otro: una parte va en rojo solo si pasó su tiempo normal y ya amenaza el START planeado.
- **El FIELD lo libera lo primero que llegue:** el toque del Head Referee o el marcador.
- **Suena una vez por MATCH**, y solo si el START estimado va más de 3 min tarde.
- **Descanso de T406** (5 min por equipo desde su marcador, en Qualification): mientras corre, Reset, Entrada, Checklist y Arranque no van tarde. Es un aviso, no un candado.
- **Reglas fijas en una función pura** (`src/cycle.rs`), sin modelo y sin reloj: con las mismas horas siempre responde lo mismo, y se puede repetir un evento grabado.
- **Solo lo recibe el FTA.** Ruta aparte (`GET /api/v1/cycle/{id}`), 403 para los demás roles. Las partes llevan nombre de función, nunca de persona.
- **Sin conexión con FTC Live no hay dato:** ni rojo ni sonido. Una parte que solo cierra FTC Live (Revisión, Arranque) queda «sin dato» si empezó antes de reconectar, porque su aviso pudo perderse.

## Detalles que salieron al programarlo
- Con los equipos ya en cancha, un reset sin marcar no detiene nada. Con las cuatro estaciones listas, ese toque es lo que falta.
- Entrada no se pone en rojo mientras el reset siga abierto.
- Si solo una marca del MATCH siguiente dice que el FIELD ya estaba libre, la Revisión no se mide.
- Los tres avisos viejos (`CYCLE_LONG`, `HANDOFF_SLOW`, `HR_LONG`) quedan solo para el FTA y solo cuando el ciclo no se puede medir contra un plan.

## Consecuencias
- El FTAA gana un toque, «Equipos en cancha». Si nadie lo toca, cuenta el primer robot revisado.
- Sin Nexus, la app pide a FTC Live la hora del siguiente MATCH: una consulta más por carga, y ninguna si quedan menos de 10 de las 30 que permite cada 5 min.
- Los tiempos normales de cada parte salieron de los ciclos rápidos de un evento de un FIELD. Falta medir más eventos.
- Las metas valen lo que valgan los toques: si se marca tarde, se mide tarde. El reporte lo advierte.
- Un ciclo normal dura 7:39 con un FIELD (el MATCH más los tiempos normales). Con un plan más corto que 4:39, el aviso suena al final de cada MATCH, porque el siguiente START ya no puede salir a menos de 3 min tarde.
