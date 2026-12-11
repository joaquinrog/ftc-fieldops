# Contributing / Contribuir

FTC FieldOps was built by and for volunteers at FIRST Tech Challenge events. Bug reports from real events, fixes, translations and ideas are all welcome.

## English

- **Before a big change,** open an issue or a Discussion so we can agree on the approach.
- **Sign off every commit** with `git commit -s`. This adds a `Signed-off-by:` line and certifies the [Developer Certificate of Origin](https://developercertificate.org/): you wrote the change, or have the right to submit it under the project's MIT license. We do not use a CLA.
- Write code, comments and identifiers in English. User-visible text goes in both Spanish and English in `web/i18n.js`. FIRST terms (FIELD, MATCH, ALLIANCE, Head Referee…) stay in English, in capitals as in the game manual.
- Run the tests in the [README](README.md#tests) before you send a pull request. CI runs them on Linux, macOS and Windows.
- If the snapshot shape changes, update `tests/fixtures/event-v2.json` in the same commit.
- Use fictional data in fixtures, screenshots and issues (team numbers 70101–70113 are used in tests). Keep real event data, minors' data and credentials out.
- Keep integrations read-only. Never add writes to FTC Live or Nexus, or interlocks that gate official operations. See [ADR-003](docs/adr/ADR-003-read-only-integrations.md).
- No new dependency without discussing it first: the binary must stay small and easy to audit.

## Español

- **Antes de un cambio grande,** abre un issue o una Discussion para acordar el enfoque.
- **Firma cada commit** con `git commit -s`. Esto agrega una línea `Signed-off-by:` y certifica el [Developer Certificate of Origin](https://developercertificate.org/): escribiste el cambio, o tienes derecho a enviarlo bajo la licencia MIT del proyecto. No usamos CLA.
- El código, los comentarios y los identificadores van en inglés. El texto que ve el usuario va en español y en inglés en `web/i18n.js`. Los términos de FIRST (FIELD, MATCH, ALLIANCE, Head Referee…) se quedan en inglés y en mayúsculas, como en el manual.
- Corre las pruebas del [README](README.es.md#pruebas) antes de mandar un pull request. El CI las corre en Linux, macOS y Windows.
- Si cambia la forma del snapshot, actualiza `tests/fixtures/event-v2.json` en el mismo commit.
- Usa datos ficticios en fixtures, capturas e issues (las pruebas usan los equipos 70101–70113). Nada de datos reales de eventos, datos de menores ni credenciales.
- Las integraciones son de solo lectura. Nunca agregues escrituras en FTC Live o Nexus, ni interlocks que condicionen la operación oficial. Ver [ADR-003](docs/adr/ADR-003-read-only-integrations.md).
- Ninguna dependencia nueva sin platicarlo antes: el binario debe seguir siendo chico y fácil de auditar.
