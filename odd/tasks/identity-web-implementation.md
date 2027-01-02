# Feature: identity-web · implementación

- **Objetivo:** implementar `identity-web` y los cambios de contrato del `identity-provider`.
- **Rama y entrega:** `feat/oidc-app`; el retiro (T-08, T-09), en `feat/idp-idw-integration`; **sin commits** (`AGENTS.md`). Estrategia `ask-on-risk`.
- **Pruebas:** `cargo test` con `TEST_DATABASE_URL` hacia `postgres-test`; Vitest en `apps/identity-web`. Espejo Engram: **PENDIENTE**.

## Specs

Fuente normativa: SPEC de `identity-web` v1.0.0, `authentication` v0.14.1, `consent-and-grants` v0.5.1, `identity-and-accounts` v0.13.1 y `audit-and-security` v0.5.1. ADR aplicables: ADR-001 a ADR-006, IDW-ADR-001, IDW-ADR-003 (sustituye a IDW-ADR-002) e IDP-ADR-002.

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
| T-08 | Retiro del HTML del motor; `/account/callback` y el fin del cierre de sesión terminan en la interfaz | US-016 (FR-065), FR-074, FR-075 | hecha; pendiente de revisión humana |
| T-09 | Publicación local sin interruptor de pantallas y prueba manual de una aplicación en el navegador | US-016 | hecha; pendiente de revisión humana |
| T-10 | Textos en plantillas JSON con `react-i18next`, listos para traducir | NFR-002, NFR-004, PROP-001 | hecha; pendiente de revisión humana |
| T-11 | Botones a todo el ancho en el teléfono, código en casillas y tema a mano | US-004, US-014 (FR-076 a FR-078) | hecha; pendiente de revisión humana |

## Decisiones (revisar)

- **D-1.** La cabecera acordada es `X-Forwarded-For` con una sola IP; una lista se rechaza. Proxies en `IDP_TRUSTED_PROXIES`.
- **D-2.** Rutas nuevas: `/consent/interactions/{id}`, `/accounts/me*`, `/accounts/sign-in`, `/accounts/cancel-deletion` y `/accounts/terms`.
- **D-3.** Enlaces legales en `IDP_TERMS_URL` e `IDP_DATA_POLICY_URL`, opcionales; sin ellas la API responde `null`.
- **D-4.** El motor entrega el trazo del QR y la interfaz lo dibuja: IDW-ADR-002 no admite otra dependencia en la interfaz.

- **D-5.** «Sesión cerrada» (FR-104 de `authorization`) y el fallo de `/account/callback` eran HTML del motor que FR-065 no nombraba. ADR-006 solo admite la página de error: el motor redirige a `/signin/signed-out` y a `/account/sign-in-failed`, que muestra la interfaz.
- **D-6.** Sin pantallas en el motor no hay a dónde devolver un grupo de rutas (BR-008): se retiran `IDW_SIGNIN`, `IDW_CONSENT` e `IDW_ACCOUNT`.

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
- **L19 (2027-01-01, usuario, literal):** «El IdP ya completo 4 fases, tiene pendientes otras fases, por otro lado el IdW que es la interfaz visual del IdP ya tiene sus vistas y esta listo para integrarse. En este loop vamos a eliminar las vistas html del motor directamente y vamos a completar el flujo para probar ambos en conjunto desde un navegador, las pruebas las hare yo manuales. Revisa la documentacion y las ODD para ver que esta pendiente, resolverlo y yo poder probar.» Es la aprobación del retiro que exigía FR-065.
- **L20 (2027-01-01), T-08 y T-09.** RED: `no_screens.rs` en el motor y dos pruebas de Playwright. Suite del motor con PostgreSQL: 99 binarios, 3597 correctas, 0 fallidas, 1 ignorada; `clippy` y `fmt`, limpios. Interfaz: 12 de Vitest y 100 de Playwright. En una pila desechable con las imágenes reales: `full-stack.spec.ts`, `oidc_flow.py`, `gateway.check.mjs` y `demo_app.py` recorrida en Chrome, correctos.
- **L21 (2027-01-01), defecto previo corregido.** Dos pulsaciones rápidas de Enter enviaban dos veces (FR-006): la pantalla se entera tarde de que hay un envío en curso. `src/lib/send.ts` descarta la segunda en todos los envíos.
- **Riesgo:** ítems 2 (pantallas de autenticación) y 3 (rutas HTML retiradas).
- **Pendiente del usuario:** aprobar FR-074, FR-075 y el cambio de FR-104; borrar los archivos sin uso de las pantallas (ningún módulo los incluye; el borrado está vetado para el agente); registrar el cliente de «Mi cuenta» en su entorno local.
- **L22 (2027-01-01), verificador independiente de T-08 y T-09 (por lectura).** Sin defectos de seguridad ni de funcionamiento. Corregida la documentación: el ejemplo de Caddy para Render enviaba las pantallas al motor (validado con `caddy validate`; sin probar en Render), y FR-104, BR-021 y el README del motor contradecían el retiro.
- **L23 (2027-01-01, usuario, literal):** «Deja listo el IDW para las traducciones i18n, implementa la libreria react-i18next y el uso de templates en json que define la libreria.»
- **L24 (2027-01-01), T-10.** RED: `tests/i18n.test.ts` encontró los textos escritos en los componentes. Resultado: 17 pruebas de Vitest y 101 de Playwright correctas, sin cambiar los textos visibles. Con un pseudoidioma, 17 pantallas sin textos fuera de las plantillas. El inicio de sesión pasó de 126 a 144 KB comprimidos (límite: 150); el registro y los textos de «Mi cuenta» y del consentimiento se descargan aparte. Riesgo: ninguno.
- **L25 (2027-01-01, usuario, literal):** «Acepto la ADR, por ahora mantengamos solo el español, la libreria de i18n es unicamente por consistencia y fuente de la verdad de textos en las plantillas.» IDW-ADR-004 pasa a `Aceptado`.
- **L26 (2027-01-01), correo real en local.** `docker-compose.smtp.yaml` deja que las `IDP_SMTP_*` de `.env.local` reemplacen a Mailpit. Comprobado con valores falsos en un contenedor aparte; sin probar contra Google Workspace.
- **L27 (2027-01-01, usuario, literal):** «La idea es configurar el SMTP de gmail con retransmision SMTP que es lo recomendable, no con clave de aplicacion». La URL admite la retransmisión sin cambios en el motor: `smtp://smtp-relay.gmail.com:587/yimall.co?tls=required`; prueba nueva en `tests/smtp_delivery.rs`. Sin probar contra Google.
- **L28 (2027-01-01, usuario, literal):** «Vamos a hacer unos ajustes a nivel de UI: - En mobile los botones deben ocupar todo el ancho. - El verificador de codigo deberia ser un campo tipo TOPT que reciba unicamente los caracteres indicados. - Habilitar el cambio de tema en el IdW.»
- **L29 (2027-01-01), T-11.** RED en las tres pruebas nuevas. Sin dependencias nuevas: `OTPField` de Base UI y una lista nativa para el tema. El componente de códigos llevaba el inicio de sesión a 155 KB: segundo factor, inscripción, recuperación y registro se descargan al llegar a ellos (`src/ui/part.tsx`) y quedó en 144 KB. Regresión encontrada por las pruebas y corregida: el código de respaldo compartía el valor con las casillas. Riesgo: ninguno; no cambia qué se envía al motor.
