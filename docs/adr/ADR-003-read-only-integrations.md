# ADR-003 · Integraciones de solo lectura (FTC Live, Nexus)

Fecha: 27-nov-2026 · Estado: aceptado (autorizado por el FTA del evento)

## Decisión
- **FTC Live:** un solo WebSocket a `ws://<server>/api/v2/stream/?code=<event>`. Con `MATCH_LOAD` se hace un GET REST puntual para traer los equipos. Reconexión con backoff exponencial y jitter (de 1 s a 30 s como máximo). Respeta el límite documentado en 2020: 30 req / 5 min con MATCH cargado. Nunca hace POST/PUT/DELETE. La llave es opcional y solo si el Scorekeeper la aprueba.
- **Nexus:** GET `/event/{key}` y `/event/{key}/inspection` cada 30 s o más, con el header `Nexus-Api-Key`. Atribución con enlace a Nexus visible en la vista FTA.
- Ambas tienen un switch en `DIR/sources.json` y reportan su estado OK/STALE/OFF/ERROR. Si fallan, la UI muestra STALE/UNKNOWN, nunca verde.
- Las llaves viven en `local_private/*.key` con permisos 0600. Nunca van en argumentos, logs ni commits.
- Los endpoints de FTC Live 26-27 **no están confirmados**: se revisan en `/swagger-docs/` del Scoring System. Actualización: confirmados en campo con FTC Live v8.1.0 (nov-2026).

## Consecuencias
Si una fuente no responde, el FTAA captura el MATCH a mano con la acción `attempt` (fuente MANUAL). Nada depende de las integraciones.
