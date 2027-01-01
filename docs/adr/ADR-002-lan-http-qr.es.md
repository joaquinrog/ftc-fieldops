# ADR-002 · LAN por HTTP con claves por QR

Fecha: 27-nov-2026 · Estado: aceptado (FTA del evento, plan Ready Check)
Reemplaza: el gate «LAN solo detrás de proxy HTTPS».

## Contexto
Las tablets de los FTAA y los monitores de los FIELD tienen que conectarse a la laptop del FTA en la Wi-Fi aislada del evento. Son iPhone, iPad y Android variados. Para servir HTTPS haría falta instalar una CA en cada dispositivo, y no había tiempo antes de ese primer evento.

## Decisión
- HTTP simple en la Wi-Fi aislada del evento, escuchando solo en la IP LAN de la laptop (`fieldops DIR PORT real http://IP:PORT`).
- Una clave por persona, limitada al evento y revocable desde la vista FTA. Se entrega por QR con la URL `http://IP:PORT/#k=<clave>`. El fragmento no se manda al servidor ni queda en sus logs.
- Se mantiene la guarda de Host/Origin.

## Riesgo aceptado
Cualquiera conectado a esa Wi-Fi podría capturar una clave. Mitigación: es una red cerrada; los datos no son sensibles (estados de checklist, números de equipo); no se guardan datos de menores; la clave se revoca al momento; la app es auxiliar y no controla nada; el puerto se abre solo en esa interfaz (cambio de firewall aprobado por el FTA).

## Consecuencias
- HTTPS en la LAN queda como mejora (fase 2).
- Si la app falla, el evento sigue con operación verbal: la app no es interlock.
