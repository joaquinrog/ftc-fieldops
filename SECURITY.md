# Security policy

[Español](#política-de-seguridad)

FTC FieldOps runs on an event LAN and hands out revocable keys by QR. If you find a way to read or change event data without the right key, to get the operator key, or to reach the server from outside the LAN it is bound to, please report it privately.

## Report a vulnerability

Use **Security → Report a vulnerability** on this repository (GitHub private vulnerability reporting). Do not open a public issue, and do not include real event data or keys in the report.

You should get an answer within 7 days. Fixes ship as a new release, and the advisory is published after the release.

## Supported versions

Only the latest release gets security fixes.

## Scope notes

- HTTP on an isolated event LAN is a documented decision ([ADR-002](docs/adr/ADR-002-lan-http-qr.md)): traffic is not encrypted. Reports that only say "it uses HTTP" are out of scope; ways around the Host/Origin checks or key handling are in scope.
- On Windows the data files rely on the permissions of the user's folder, not on 0600/0700 modes (see [how to install it](docs/install.md)).

---

# Política de seguridad

FTC FieldOps corre en la LAN de un evento y reparte llaves revocables por QR. Si encuentras cómo leer o cambiar datos del evento sin la llave correcta, obtener la llave del operador o llegar al servidor desde fuera de la LAN donde escucha, repórtalo en privado.

## Reportar una vulnerabilidad

Usa **Security → Report a vulnerability** en este repositorio (reporte privado de GitHub). No abras un issue público ni incluyas datos reales de un evento o llaves en el reporte.

Deberías recibir respuesta en 7 días como máximo. El arreglo sale en una versión nueva y el aviso se publica después.

## Versiones con soporte

Solo la última versión recibe arreglos de seguridad.

## Notas de alcance

- HTTP en la LAN aislada del evento es una decisión documentada ([ADR-002](docs/adr/ADR-002-lan-http-qr.es.md)): el tráfico no va cifrado. Un reporte que solo diga «usa HTTP» queda fuera de alcance; las formas de saltarse la validación de Host/Origin o el manejo de llaves sí entran.
- En Windows, los archivos de datos dependen de los permisos de la carpeta del usuario, no de los modos 0600/0700 (ver [la instalación](docs/install.es.md)).
