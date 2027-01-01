# Red y laptop de respaldo

Qué red usar, qué laptop y qué hacer si falla la laptop de scoring. [Read in English](network.md).

## Pregunta primero

Los celulares y las tablets tienen que llegar a la laptop que corre FieldOps. En nuestros eventos fue por la red de scoring, y la [FTC Live Setup Guide](https://ftc-resources.firstinspires.org/ftc/event/scoring-setup) (26-27.1, p. 5) pide una red «not shared with other users or applications», es decir, que no se comparta con otros usuarios ni aplicaciones. Lo que cumple la guía es un router aparte. Para usar la red de scoring, enséñale FieldOps al Scorekeeper y al Technical Director antes del evento, y haz lo que ellos decidan:

- **Si aceptan compartirla:** sigue esta página. FieldOps deja abierta una conexión para escuchar a FTC Live, y le pide el MATCH que se carga, su hora y la del siguiente, y los MATCHES activos al conectarse: nunca más de 30 consultas cada 5 minutos. Nunca le escribe.
- **Si prefieren que no, o hay duda:** usa otro router para FieldOps y sus celulares, y deja FTC Live apagado en `sources.json`. Todo funciona a mano, menos el [ritmo del ciclo](cycle.es.md).

Mantén FieldOps fuera de redes públicas, del Wi-Fi de la sede y de Internet.

## Usa la laptop de respaldo

No corras FieldOps en la laptop de scoring. La [Tournament Guide](https://ftc-resources.firstinspires.org/ftc/event/tournament-guide) (26-27.1, p. 65) recomienda «spare laptops where possible», o sea, llevar laptops de respaldo si se puede, y esa laptop puede hacer dos trabajos: guardar el respaldo de FTC Live y correr FieldOps.

FTC Live trae su propio servidor de respaldo. Lo configura el Scorekeeper, con la misma versión en las dos laptops. En la v8.1.0 es así:

1. **Laptop de respaldo:** en FTC Live, abre **Manage Server → Advanced Management** y elige **Become Replica**. Muestra una contraseña de replicación.
2. **Laptop de scoring:** en la misma página, elige **Add remote server**, escribe la dirección de la laptop de respaldo y después esa contraseña. La página dice cuándo fue el último respaldo.
3. **FieldOps**, en la laptop de respaldo: [instálalo](install.es.md) y pon en `base_url` de [`sources.json`](sources.es.md) la dirección de la laptop de **scoring**. Una réplica no abre sus eventos ni su API hasta que toma el relevo.

## Si falla la laptop de scoring

El cambio de servidor lo decide el Scorekeeper. FieldOps no lo hace ni lo necesita: el reset, las revisiones, los ISSUEs y el handoff siguen a mano con todo lo ya registrado, y a los 30 segundos sin mensajes el FTA ve que no hay datos de FTC Live.

1. Asegúrate de que la laptop de scoring de verdad esté apagada. FTC Live advierte que **Become Primary** «should only be done if the current primary server is now offline»: solo si la principal ya está fuera de línea.
2. En la laptop de respaldo, elige **Become Primary**.
3. **Revisa el último marcador antes de seguir.** En nuestro ensayo, FTC Live mandó la copia antes de incluir el marcador recién confirmado. El último MATCH confirmado regresó como no jugado, tres de tres veces. Si falta, captúralo otra vez en FTC Live.
4. Abre las pantallas y las tablets de los referees en la dirección nueva.
5. Entre MATCHES, cambia `base_url` a la dirección de la laptop de respaldo, reinicia FieldOps y vuelve a cargar el MATCH en FTC Live. FieldOps conserva sus checklists y su propia dirección no cambia.
6. Si la primera laptop regresa, no vuelve al trabajo sola: una de las dos tiene que ser la réplica. Volver a ser réplica genera una contraseña nueva.

Lo ensayamos el 1 de enero de 2027 con dos FTC Live v8.1.0 en una misma computadora, en una red aislada. No lo hemos hecho a medio evento real ni con otras versiones.

## Dirección y firewall

Recomendamos una IP fija fuera del rango DHCP, acordada con quien administra la LAN. Conecta la laptop por cable cuando sea posible. Si cambia la dirección, vuelve a generar las tarjetas. Limita la regla de firewall del puerto 8765 a la interfaz de la LAN del evento.

FieldOps escucha solo en la IP de esa dirección. Usa HTTP, sin cifrado, para que nadie tenga que instalar un certificado en cada celular ([ADR-002](adr/ADR-002-lan-http-qr.es.md)): por eso la red tiene que estar aislada. Las claves se pueden revocar en cualquier momento.
