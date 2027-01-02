# Registros de Decisiones de Arquitectura (ADR) — `identity-web`

Registro de las decisiones arquitectónicas propias de ***identity-web***, la interfaz de identidad de Yimall. Prefijo de ID: `IDW` (`IDW-ADR-NNN`).

***identity-web*** hereda todas las [ADR globales](../README.md) vigentes. Una ADR de esta carpeta solo prevalece sobre una global cuando está `Aceptada` y lo declara en su campo `Prevalece sobre` (ver [Jerarquía](../README.md#jerarquía)).

| ID | Título | Estado | Fecha | Prevalece sobre | Sustituido por |
| --- | --- | --- | --- | --- | --- |
| [IDW-ADR-001](IDW-ADR-001-use-react-with-vite-as-static-files.md) | Construir la interfaz de identidad con React y Vite como archivos estáticos | Aceptado | 2027-01-01 | — | — |
| [IDW-ADR-002](IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md) | Componer una interfaz sobria con la marca y pocas dependencias | Sustituido por IDW-ADR-003 | 2027-01-01 | — | [IDW-ADR-003](IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md) |
| [IDW-ADR-003](IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md) | Adoptar el lenguaje visual del portal con flujos paso a paso | Aceptado | 2027-01-01 | — | — |
| [IDW-ADR-004](IDW-ADR-004-translate-with-i18next-and-json-templates.md) | Traducir la interfaz con i18next y plantillas JSON | Aceptado | 2027-01-01 | — | — |

## Estados

Los mismos del [índice global](../README.md#estados): `Propuesto`, `Aceptado`, `Rechazado` y `Sustituido por IDW-ADR-xxx`.
