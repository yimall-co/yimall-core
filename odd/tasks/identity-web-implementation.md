# Feature: identity-web · implementación

- **Objetivo:** implementar `identity-web` y los cambios de contrato del `identity-provider`.
- **Rama y entrega:** `feat/oidc-app`, **sin commits** (`AGENTS.md`). Estrategia `ask-on-risk`.
- **Pruebas:** `cargo test` con `TEST_DATABASE_URL` hacia `postgres-test`; Vitest en `apps/identity-web`. Espejo Engram: **PENDIENTE**.

## Specs

Fuente normativa: SPEC de `identity-web` v1.0.0, `authentication` v0.14.1, `consent-and-grants` v0.5.1, `identity-and-accounts` v0.13.1 y `audit-and-security` v0.5.1. ADR aplicables: ADR-001 a ADR-006, IDW-ADR-001 e IDW-ADR-002.

## Tasks

| ID | Tarea | Historias | Estado |
| --- | --- | --- | --- |
| T-01 | IP del cliente detrás del proxy | US-024 de `audit-and-security` | código, pruebas y README; verificada |
| T-02 | API de consentimiento | US-014 de `consent-and-grants` | código, pruebas y README; verificada |
| T-03 | API de la cuenta propia y términos | US-026 de `identity-and-accounts` | código, pruebas y README; verificada |
| T-04 | Contrato de pasos | US-021 de `authentication` | hecha |
| T-05 | Mockups | OQ-004 | versión 2 aprobada |
| T-06 | Base de `apps/identity-web` y Caddy local | US-001, US-016 | hecha; probada con el motor real |
| T-07 | Pantallas | US-002 a US-015 | hecha y verificada |
| T-08 | Retiro del HTML | US-016 | exige aprobación del usuario (FR-065) |

## Decisiones (revisar)

- **D-1.** La cabecera acordada es `X-Forwarded-For` con una sola IP; una lista se rechaza. Proxies en `IDP_TRUSTED_PROXIES`.
- **D-2.** Rutas nuevas: `/consent/interactions/{id}`, `/accounts/me*`, `/accounts/sign-in`, `/accounts/cancel-deletion` y `/accounts/terms`.
- **D-3.** Enlaces legales en `IDP_TERMS_URL` e `IDP_DATA_POLICY_URL`, opcionales; sin ellas la API responde `null`.
- **D-4.** El motor entrega el trazo del QR y la interfaz lo dibuja: IDW-ADR-002 no admite otra dependencia en la interfaz.

## Log

- **L1 (2027-01-01, usuario, literal):** «Si, arranca con el orden indicado. Continua con el resto de tareas definidas para la implementacion del IDW.»
- **L2 (2027-01-01), pruebas.** RED observado solo en T-01. Suite dirigida de T-02 y T-03: 171 correctas y 1 fallida por una expectativa errónea, corregida y repetida en verde. Suite completa: interrumpida por disco lleno con 35 de 95 archivos de prueba corridos, 591 correctas y 0 fallidas.
- **L3 (2027-01-01), disco.** El usuario liberó el espacio con `cargo clean`. La suite se compila sin depuración ni caché incremental, por variables de entorno.
- **L4 (2027-01-01), T-06.** 12 pruebas de Vitest correctas; build de 68 KB de JavaScript comprimido. `gateway.check.mjs` correcto con los tres grupos en `web` y en `engine`, contra un motor simulado; la página carga en Chrome con la CSP real y sin violaciones.
- **L5 (2027-01-01), verificador independiente (por lectura).** Sin defectos de seguridad en el motor. Corregido: `server` podía tomar la dirección fija de `gateway` en `docker-compose.yaml` (reproducido y comprobado con `ip_range`). Corregido: un proxy escrito como `::ffff:a.b.c.d` se aceptaba y nunca coincidía. Observación previa a este cambio y sin tocar: sin IP conocida, `/token` usa un límite común para todos.
- **L6 (2027-01-01), suite completa.** 97 binarios, cuatro a la vez: 5 fallas por tiempos bajo carga (`authn_lockout`, `authn_notifications` ×2, `storage_contract`, `authz_app`). Repetidas aisladas, las cinco pasan.
- **L7 (2027-01-01), cierre de T-01 a T-04.** Sobre el código final: `audit_client_ip` y `authn_app_wiring`, `clippy -D warnings` y `fmt --check` (salida en la sesión).
- **L8 (2027-01-01, usuario, literal):** «Vamos a hacer algunos ajustes a la UI del inicio. - Las pantallas mas modernas. - Basate en la linea visual del portal web - EL registro de usuarios debe ser paso a paso, al igual el inicio de sesion. - Utilizar glassmorphism, bento grid, liquid glass donde aplique. - Revisa referencias generales. Revisa las skills disponibles de emil Kowalski /ui-research»
- **L9 (2027-01-01), versión 2 de los mockups.** Flujos recorridos en Chrome, en los dos temas y en móvil, sin errores de consola. Falta medir el contraste sobre el vidrio. Si se aprueba: ADR que sustituya a IDW-ADR-002, cambio de BR-006 y de las historias US-002, US-007 y US-014, y ajuste de «Account screens» en `DESIGN.md`.
- **L10 (2027-01-01, usuario, literal):** «Apruebo la direccion, pero hay una correcion, en el stepper de crear cuenta, en el paso de nacimiento, son 3 inputs seguidos que se des bordan y aparte son de texto libre»
- **L11 (2027-01-01), aplicado.** Fecha con listas de día, mes y año. Medido en Chrome: sin desbordes en ningún paso a 1280, 861, 390, 360 y 320 px; contraste mínimo sobre vidrio 6,06:1. IDW-ADR-003 (Propuesto), SPEC de `identity-web` v1.1.0 y US-002, US-007 y US-014 modificadas.
- **L12 (2027-01-01, usuario, literal):** «Perfecto, ahora funciona correctamente, acepto la ADR y re-apruebo la SPEC. Continua con la implementacion siguiendo la documentacion y el contexto actual.»
- **L13 (2027-01-01), T-07.** Pantallas de US-001 a US-015. Playwright en Chrome, contra el build con la CSP de producción: 85 correctas (computador y teléfono, axe AA en los dos temas, 320 px). Recorrido completo contra el motor real detrás de Caddy, en una base desechable: correcto. Medido en un teléfono simulado (4G lenta, CPU ×4): LCP 1,8 s y 128 KB de JavaScript comprimido.
- **L14 (2027-01-01), hallazgos del recorrido real.** Caddy entregaba a la interfaz las hojas de estilo de las páginas de error del motor: corregido. Tras cambiar la contraseña las sesiones se cierran por el outbox, hasta 1 segundo después (ADR-004): la pantalla lo dice así. La auditoría registra la IP del cliente y no la del proxy.
- **Sin probar:** Firefox, Edge y Safari (NFR-005; sus motores no están instalados) y NFR-006.
- **L15 (2027-01-01), verificador independiente de T-07 (por lectura).** Sin fugas de secretos, redirecciones abiertas ni enumeración de cuentas. 12 hallazgos confirmados en la recuperación de errores: se reprodujeron con 13 pruebas que fallaban (`e2e/interrupted.spec.ts`) y se corrigieron. Los principales: una solicitud vencida a mitad del flujo dejaba a la persona sin salida; pedir otro código ocultaba el campo; un token CSRF perdido en «Mi cuenta» no se renovaba; una contraseña escrita podía enviarse con otro correo.
- **L16 (2027-01-01), pendiente de decisión del usuario.** (a) En el motor, si la inscripción de un factor termina sin lugar para otra sesión, el factor queda guardado pero los códigos de respaldo generados se pierden (`confirm_enrollment`, comportamiento anterior a esta feature). (b) FR-061 pide token CSRF en todo cambio de estado, pero las rutas de registro, verificación, reenvío y cancelación del borrado no usan uno.
- **L17 (2027-01-01, usuario, literal):** «ajusta el requisito FR-061 para exceptuar esas cuatro rutas». Aplicado en la SPEC de `identity-web` v1.2.0 y en US-015. Queda abierto solo el punto (a) de L16.
- **L18 (2027-01-01), integración de `feat/oidc-release`.** `app.rs` con el orden indicado por el usuario: salud, `behind_trusted_proxies` y, como capa más externa, `with_request_logs`. `client_ip.rs` usa `tracing` (IDP-ADR-002). FR-067 y FR-101 de `authentication` v0.15.0 recogen los inicios de sesión a medias, pendientes de aprobación.
