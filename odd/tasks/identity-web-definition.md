# Feature: identity-web · definición

- **Objetivo:** especificar la UI de identidad independiente (`identity-web`) y los cambios de contrato que exige al `identity-provider`. Solo documentación.
- **Rama y entrega:** `feat/oidc-app`, **sin commits** (`AGENTS.md`). Estrategia `ask-on-risk`.
- **Pruebas:** N/A, sin código. Comprobación estructural: enlaces, IDs y trazabilidad. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

- **S1.** Arquitectura: «la viabilidad va en la opcion A» (UI en el mismo origen que el IdP, detrás de un proxy inverso). Proxy: Caddy.
- **S2.** «acepto que las pantallas requieran Javascript».
- **S3.** «vamonos con React + Vite», servido como archivos estáticos.
- **S4.** «definir la documentacion a nivel de SPECs, modificaciones de los SPECs necesarios, definicion de historias de usuario, proposals y el nuevo proyecto si quedaria encajado en identity-web».
- **S5.** Alcance del MVP: «Todo, con «Mi cuenta»».
- **S6.** Idioma: «Solo español». Apariencia: «Marca sobria, claro y oscuro».

### ADR aplicables

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | La lógica sigue en Rust; `identity-web` solo presenta |
| ADR-002 a ADR-005 | Sin cambios de persistencia ni de integración entre contextos |
| IDP-ADR-001 (Propuesto) | La foto de perfil sigue fuera |
| ADR-006, IDW-ADR-001, IDW-ADR-002 (Aceptados) | Se redactan en esta feature |

## Tasks

| ID | Tarea | Specs | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | ADR-006, IDW-ADR-001, IDW-ADR-002 e índices | S1, S2, S3, S6 | inline | hecha |
| T-02 | SPEC de `identity-web` y README | S4, S5, S6 | inline | hecha |
| T-03 | Historias de usuario de `identity-web` | S4, S5 | inline | hecha |
| T-04 | Proposals de `identity-web` | S4 | inline | hecha |
| T-05 | Cambios en las SPEC del `identity-provider` y sus historias nuevas | S1, S2, S4 | inline | hecha |
| T-06 | Comprobación de enlaces, IDs y trazabilidad | todas | inline | hecha |

## Log

- **L1 (2027-01-01, usuario, literal):** «En este caso, acepto que las pantallas requieran Javascript y la viabilidad va en la opcion A. Por lo tanto, iniciemos como se debe; definir la documentacion a nivel de SPECs, modificaciones de los SPECs necesarios, definicion de historias de usuario, proposals y el nuevo proyecto si quedaria encajado en identity-web. Ahora antes de iniciar, que framework seria ideal para esto, yo seguiria con NextJS.»
- **L2 (2027-01-01, usuario, literal):** «Siendo asi, vamonos con React + Vite»
- **L3 (2027-01-01), respuestas del usuario:** alcance «Todo, con «Mi cuenta»»; idiomas «Solo español»; apariencia «Marca sobria, claro y oscuro»; proxy «Caddy».
- **L4 (2027-01-01), hallazgos en el código.** El login, el segundo factor, la inscripción, la recuperación, el cierre de sesión y el autorregistro ya tienen API JSON. El consentimiento y «Mi cuenta» solo existen como HTML. La IP del cliente sale del socket y `X-Forwarded-For` se ignora: detrás de un proxy, el bloqueo global de IP dejaría fuera a todos los usuarios.
- **L5 (2027-01-01), resultado.** `identity-web` v0.1.0: 65 FR, 7 NFR, 8 BR, 16 historias y 7 propuestas. En el motor: `authentication` v0.14.0 (US-021), `consent-and-grants` v0.5.0 (US-014), `identity-and-accounts` v0.13.0 (US-026) y `audit-and-security` v0.5.0 (US-024).
- **L6 (2027-01-01), comprobación.** Script de un solo uso sobre los 48 archivos Markdown tocados: IDs únicos, historias y etiquetas Gherkin contra requisitos existentes, y referencias cruzadas de `identity-web` a los contextos: sin fallos.
- **L7 (2027-01-01, usuario, literal):** «Si, aplica las recomendaciones. Por otro lado, apruebo la modificacion de las SPECs y tambien apruebo la nueva SPEC y las historias de usuario»
- **L8 (2027-01-01), aplicado.** `identity-web` v1.0.0 con OQ-001 a OQ-004 respondidas y las 16 historias en `ready`; las SPEC del motor suben a v0.14.1, v0.5.1, v0.13.1 y v0.5.1, con sus cuatro historias nuevas y las tres modificadas en `ready`.
- **L9 (2027-01-01, usuario, literal):** «Acepto las nuevas ADR, tanto las de IDW y ADR-06»
- **L10 (2027-01-01), aplicado.** Las tres ADR pasan a `Aceptado`. Las preguntas de ADR-006 pasan a puntos de acción: no cambian la decisión.
- **Pendiente del usuario:** infraestructura y dominio de producción (ADR-006), antes de publicar. Definición cerrada. Siguiente paso: implementar US-024 de `audit-and-security` y preparar los mockups.
