# Registros de Decisiones de Arquitectura (ADR) — `identity-provider`

Registro de las decisiones arquitectónicas propias del ***identity-provider***. Prefijo de ID: `IDP` (`IDP-ADR-NNN`).

El ***identity-provider*** hereda todas las [ADR globales](../README.md) vigentes. Una ADR de esta carpeta solo prevalece sobre una global cuando está `Aceptada` y lo declara en su campo `Prevalece sobre` (ver [Jerarquía](../README.md#jerarquía)).

| ID | Título | Estado | Fecha | Prevalece sobre | Sustituido por |
| --- | --- | --- | --- | --- | --- |
| [IDP-ADR-001](IDP-ADR-001-store-profile-pictures-in-an-object-store.md) | Guardar las fotos de perfil en un almacenamiento de objetos | Propuesto | 2027-01-01 | — | — |
| [IDP-ADR-002](IDP-ADR-002-emit-structured-logs-with-tracing.md) | Emitir logs estructurados en JSON con `tracing` | Aceptado | 2027-01-01 | — | — |

## Estados

Los mismos del [índice global](../README.md#estados): `Propuesto`, `Aceptado`, `Rechazado` y `Sustituido por IDP-ADR-xxx`.
