# Feature: identity-provider · correo por SMTP

- **Objetivo:** enviar por SMTP los correos de `identity-and-accounts` y `authentication`, con un buzón local (Mailpit) para recorrer OpenID Connect y OAuth 2.0 de principio a fin en desarrollo.
- **Rama y entrega:** `feat/smtp`; **sin commits** (`CLAUDE.md`: todo cambio lo revisa y confirma una persona).
- **Pruebas:** `cargo test` (con `TEST_DATABASE_URL`) y `scripts/oidc_flow.py` contra el servicio real. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

| ID | Requisito | Fuente |
| --- | --- | --- |
| S1 | «Implementos el uso de SMTP en local para hacer pruebas» | Usuario; `authentication` secciones 6 y 15 («SMTP genérico configurable»), FR-030, FR-072 a FR-075; `identity-and-accounts` FR-003, FR-010 |
| S2 | «poder hacer todo el flujo de OpenidConnect y OAuth2 completo» | Usuario |
| S3 | Un envío fallido no rompe el flujo ni se reintenta | FR-039, FR-076; FR-081 de `identity-and-accounts` |
| S4 | Correos en español; ni códigos ni direcciones en los logs | NFR-007 de `authentication`; NFR-010 y NFR-008 de `identity-and-accounts` |

## ADR aplicables y cumplimiento

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Rust sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| ADR-002 | Sin tablas. Cada contexto conserva su puerto, sus tipos y sus textos; no se llaman entre sí |
| ADR-003, ADR-005 | No aplican: no hay persistencia |
| ADR-004 | Sin cambios: el correo sigue saliendo después de confirmar la transacción y no pasa por el outbox |

No hay ADR propias del Identity Provider.

## Decisiones tomadas sin el usuario (revisar)

| ID | Decisión |
| --- | --- |
| D-01 | `src/smtp.rs` es un módulo técnico transversal, como `src/outbox`: solo transporte y configuración. Los textos viven en el `SmtpEmailSender` de cada contexto. |
| D-02 | Dependencia nueva: `lettre`, con `rustls`, `ring` y `webpki-roots`, que el servicio ya usaba. Sin pool: una conexión por correo. |
| D-03 | `smtp://` sin TLS impide arrancar salvo con `IDP_SMTP_ALLOW_PLAINTEXT=true`: los códigos viajarían en claro. |
| D-04 | Sin `IDP_SMTP_URL` se conserva `DevEmailSender` y el arranque avisa de que los correos no se envían. |
| D-05 | En los logs solo queda la clase del fallo y el código SMTP: el texto del servidor puede citar la dirección. |
| D-06 | `argon2` y `blake2` se compilan optimizados en el perfil `dev`: sin eso, inscribir un segundo factor con `cargo run` superaba los 2 s de `authentication` y respondía 503. |

## Pendiente

- **Antes de producción:** en la recuperación, el envío SMTP solo ocurre si la cuenta existe y la petición lo espera (hasta 2 s), así que el tiempo de respuesta puede revelar qué correos tienen cuenta (NFR-006, FR-059). Con el buzón en memoria no se notaba. Exige sacar el envío de la petición, un cambio de diseño que decide el usuario.
- `.env.example` no menciona `IDP_SMTP_*` y conserva el comentario «no hay SMTP real todavía»: los permisos de la sesión impiden editar `.env.*`.
- Sin probar: el contenedor `server` del compose con Mailpit y un proveedor SMTP real con TLS.

## Tasks

- [x] T1 Módulo `smtp`, adaptadores por contexto y cableado (S1, S3, S4). Inline.
- [x] T2 Mailpit en `docker-compose.yaml` y README (S1). Inline.
- [x] T3 `scripts/oidc_flow.py` y recorrido completo real (S2). Inline.

## Log

- L1 (2026-12-31), petición original: «Implementos el uso de SMTP en local para hacer pruebas y poder hacer todo el flujo de OpenidConnect y OAuth2 completo.»
- L2 (2026-12-31), evidencia: RED, `tests/smtp_delivery.rs` no compilaba sin el cableado; GREEN, 5 pruebas de entrega y 10 unitarias. Recorrido real con PostgreSQL y Mailpit (build `dev` y `scripts/oidc_flow.py`): alta, código, PKCE, segundo factor por correo, consentimiento, `token`, `userinfo`, refresh y revocación.
