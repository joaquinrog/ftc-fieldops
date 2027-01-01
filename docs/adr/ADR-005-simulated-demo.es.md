# ADR-005 · Un solo evento simulado para el comando y la página web

Fecha: 1-ene-2027 · Estado: aceptado (FTA del proyecto, plan de la v0.2.0)

## Contexto
Probar FieldOps pedía Python, copiar una llave larga y un segundo comando, y terminaba en un evento vacío. Un FTA al que se lo recomiendan no pasa de ahí.

## Decisión
- **Un simulador** (`src/simulate.rs`) juega un evento con equipos ficticios. Decide qué sigue según el estado del evento, no con un guion de tiempos fijos, así que el visitante puede adelantarse en cualquier paso.
- **Dos lugares donde corre:** `fieldops try`, con el servidor y el almacenamiento reales en `127.0.0.1`; y una página web, con las mismas reglas compiladas a WebAssembly y la interfaz real.
- **La página web no tiene servidor.** Es una carpeta de archivos estáticos. No manda nada, no guarda nada y no lleva analítica; cada visitante tiene su propio evento.
- **Un rol que alguien usa es suyo durante un minuto.** El simulador juega los demás.
- **Nunca se mezcla con un evento real.** El simulador solo arranca con `try`, en una carpeta temporal que borra al final. `real` y `demo` no lo cargan. Todo dice DEMO.

## Consecuencias
- Un cambio en las reglas llega solo a la demo; un cambio en la API hay que hacerlo en el servidor y en `demo/`.
- En la demo el MATCH dura 45 segundos, así que sus tiempos no son los de un evento.
- Las fotos, los QR, los respaldos y las personas nuevas necesitan el servidor: la página web lo dice.
