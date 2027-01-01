# Respaldos y operación manual

Si algo falla, el evento sigue con los sistemas oficiales. [Read in English](operations.md).

## Respaldo y restauración

El servidor intenta crear un respaldo verificado de SQLite cada 15 minutos en `$DATA/backups/`. Para crear una copia a demanda en un destino privado nuevo, usa este comando.

```sh
./fieldops backup "$DATA" real "$DATA/copia.sqlite3"
```

Guarda también `real.operator-key` con permisos 0600. Las fotos quedan fuera de la base SQLite, pero cada respaldo en `$DATA/backups/` también las copia en `$DATA/backups/photos/`. Para llevarte todo en una USB, copia la carpeta `backups/` completa y `real.operator-key`, y comprueba que estén las fotos. Guarda esa USB en privado. El comando `fieldops backup` solo copia la base; para ese caso copia `photos/` aparte.

Para restaurar, crea otro directorio 0700. Copia el respaldo como `real.sqlite3`, la clave correspondiente como `real.operator-key` y las fotos en `photos/`. Arranca en modo `real` con el directorio restaurado. Antes de cambiar la operación, comprueba que puedes entrar y que el evento, la revisión y las fotos esperadas están presentes. Conserva el directorio original. Si vuelves a una versión anterior, usa el respaldo previo a la actualización y su binario correspondiente.

## Después del evento

Todo lo que guardó el servidor está en la carpeta `$DATA` y en las copias que hiciste: registros, fotos de los ISSUEs y claves. Tu clave de Nexus está en el archivo que elegiste, y cada celular guarda solo su propia clave de acceso. En las fotos de robots pueden salir personas: toma solo las necesarias, y borra la carpeta y sus copias cuando ya no las necesites.

## Operación manual

Si una fuente falla, el FTA o el FTAA asignado puede capturar el MATCH manualmente en FieldOps. Confirma la programación y el estado oficial en FTC Live y la fila en Nexus. Si FieldOps deja de responder, coordina verbalmente el reset, la preparación técnica y el handoff. El evento continúa con los sistemas oficiales.
