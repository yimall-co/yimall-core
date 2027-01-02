# Feature: identity-provider · preparación para producción

- **Objetivo:** que el IdP se pueda desplegar en Render, detrás de Caddy y en el mismo dominio que la UI (`identity-web`, rama `feat/oidc-app`).
- **Rama y entrega:** `feat/oidc-release`, **sin commits** (`AGENTS.md`).
- **Pruebas:** `cargo test` en `apps/identity-provider` con `TEST_DATABASE_URL` hacia `postgres-test`. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

- **S1. Retirado.** «IP del cliente detrás de un proxy»: lo aporta `feat/oidc-app` (US-024 de `audit-and-security`, `ready`). Ver L4.
- **S2.** «Apagado ordenado»: OP-002 del [README de la especificación](../../docs/brain/identity-provider/README.md#operación).
- **S3.** «Rutas de salud»: OP-003 y OP-004.
- **S4.** «Arranque sin base»: OP-001. También sin SMTP.
- **S5.** «TLS a PostgreSQL».
- **S6.** «Un rol SQL por contexto» (ADR-002).
- **S7.** «Tiempo de respuesta en la recuperación» (NFR-006 de `authentication`).
- **S8.** «Contraseñas filtradas»: sustituir la lista provisional.
- **S9.** «Anular los inicios de sesión a medias al cambiar la contraseña».
- **S10.** «CI», «Contenedor» y «Observabilidad: logs estructurados y métricas».
- **S11.** «Conformidad OIDF y pruebas de carga».
- **S13.** «Configura lo necesario para poder hacer el despliegue», con todo en Render (L14).
- **S12.** «Términos: pedir la aceptación de una versión nueva».

Fuera: pantallas y accesibilidad (`feat/oidc-app`), flujo de dispositivo y foto de perfil.

### ADR aplicables

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| ADR-002 | Un rol por contexto con acceso solo a su esquema (S6) |
| ADR-003, ADR-005 | `sea_orm` solo en `infrastructure`; SQL a mano justificado |
| ADR-004 | El apagado deja terminar la entrega en curso del outbox |
| IDP-ADR-002 (Aceptado) | `tracing` con JSON; `clippy` impide escribir directo en la salida; `domain` y `shared_kernel` no lo usan |
| ADR-006 (Aceptado, en `feat/oidc-app`) | La IP del cliente la aporta esa rama y es previa al proxy; el IdP sigue sirviendo solo con TLS (NFR-004) |
| ADR-007 (Aceptado) | `render.yaml`: motor privado, base sin acceso externo, ningún secreto en el repositorio |

## Tasks

| ID | Tarea | Specs | Estado |
| --- | --- | --- | --- |
| T-01 | Operación segura: apagado, salud y arranque | S2 a S4 | hecha, pendiente de revisión humana |
| T-02 | Base de datos: TLS y roles | S5, S6 | hecha, pendiente de revisión humana |
| T-03 | Seguridad: recuperación, contraseñas filtradas e inicios a medias | S7 a S9 | en curso: S7 y S9 hechas; S8 espera la lista pública |
| T-04 | CI, contenedor y observabilidad | S10 | hecha; CI sin ejecutar en GitHub; métricas aplazadas (IDP-ADR-002) |
| T-05 | Conformidad, carga y términos | S11, S12 | pendiente |
| T-06 | Configuración del despliegue en Render | S13 | hecha, pendiente de revisión humana; sin desplegar |

Ruta: inline.

## Log

- **L1 (2027-01-01, usuario, literal):** «De momento estara desplegado en Render con un Proxy en Caddy para el manejo de UI e IDP sobre un mismo dominio. Por otro lado, comencemos con la operacion segura, empieza la implementacion de todos los puntos anteriores en orden.»
- **L2 (2027-01-01), Render.** Su documentación dice que los servicios privados solo tienen chequeos TCP, que `SIGTERM` llega 30 s antes de `SIGKILL`, y que la URL interna de PostgreSQL admite `sslmode=require` pero no `verify-ca` ni `verify-full`. No documenta rangos de IP de la red privada ni la cabecera con la IP del cliente.
- **L3 (2027-01-01).** FR-088 a FR-090, BR-029 y US-024 estaban citados por la ADR-006 y por el SPEC de `identity-web`, sin redactar. Se redactan aquí con los mismos ID.
- **L4 (2027-01-01, usuario, literal):** «Retira de esta rama la version de IP del cliente y deja que la aporte feat/oidc-app». La versión de esa rama ya estaba aprobada y trata la falta de una IP válida como «sin IP conocida» (503); la de aquí usaba la IP del proxy.
- **L5 (2027-01-01), S2 a S6 en la imagen real.** `scripts/smoke_test.sh` en un contenedor Linux: sin TLS a la base no arranca; listo con siete roles y migraciones; todas las conexiones cifradas; cada rol solo alcanza su esquema; `SIGTERM` termina con código 0 en 1 s.
- **L6 (2027-01-01), S7.** La recuperación guarda el código y responde; el correo sale después, y el apagado espera los que estén en curso. RED: con un proveedor que tarda 1,5 s, la respuesta tardaba lo mismo solo si la cuenta existía.
- **L7 (2027-01-01), S9.** Cambiar o recuperar la contraseña, y dar de baja la cuenta, borran también los inicios de sesión que esperan el segundo factor, antes de leer las sesiones. RED en memoria y PostgreSQL. **Pendiente de SPEC:** añadirlo a FR-101 y FR-067 de `authentication` cuando se integre `feat/oidc-app`, que también modifica ese SPEC.
- **L8 (2027-01-01), verificador independiente (solo lectura).** S2 a S7 cumplen; S9, parcial. Corregido:
	- *Alto:* un aviso de cambio de contraseña que llegaba tarde dejaba abierta la sesión de quien había puesto la anterior. Ahora `identity-and-accounts` guarda `password_changed_at` (migración 12) y `authentication` lo compara al completar el segundo factor, al iniciar sesión y al poner la contraseña en una recuperación, sin depender del aviso. Esto cierra también la carrera entre comprobar la contraseña y guardar el inicio a medias.
	- *Medio:* interbloqueo entre subir una sesión a `mfa` y cerrar las sesiones de la cuenta. Mismo orden de candados, con una prueba que falla con el orden anterior.
	- *Medio:* una contraseña de rol podía llegar al registro de PostgreSQL si faltaba otra. El script comprueba todas antes de enviar nada.
	- *Medio-bajo:* una recuperación en curso sobrevivía a un cambio de contraseña.
	- *Bajo:* README desfasado y volumen de Docker que dejaba la prueba de humo.
	- Descartado: `cargo audit` no fallará por `rsa`; RUSTSEC-2023-0071 está corregido desde la 0.10.0.
	- Sin cambiar: un `SIGTERM` durante el arranque espera a que termine; las migraciones van en una transacción, así que un corte no las deja a medias.
- **D-1.** Los instantes son segundos enteros: una contraseña comprobada en el mismo segundo del cambio se trata como la anterior. Quien entra con la nueva en ese mismo segundo debe reintentar.
- **L9 (2027-01-01), defecto previo de las pruebas.** La suite en paralelo se colgó: los candados consultivos de `authorization` no incluían el esquema y dos pruebas con esquemas distintos se esperaban entre sí. La clave usa ahora el esquema del pool, como ya hacía `consent-and-grants`; en producción es la misma.
- **L10 (2027-01-01), cierre de T-01, T-02 y T-03 (salvo S8).** Suite completa con PostgreSQL: 3618 correctas, 1 fallida, 1 ignorada. La fallida entraba con la contraseña nueva en el mismo segundo del cambio (D-1); se ajustó la prueba y `authz_app` entero pasa. No se repitió la suite completa después de ese ajuste, que solo toca una prueba. `clippy` y `fmt`, limpios; prueba de humo correcta en la imagen.
- **L11 (2027-01-01, usuario, literal):** «Siendo asi, continua con el proximo bloque. Apruebo el tracing con logs json, sin metricas por ahora y redacta la ADR para comenzar»
- **L12 (2027-01-01), observabilidad.** IDP-ADR-002 (Propuesto), OP-006 a OP-009 y `src/app/telemetry.rs`. Los 80 mensajes que iban directo a la salida pasan por `tracing`. Pruebas en `tests/logs.rs`, escritas junto con el código (sin RED previo).
- **Al integrar `feat/oidc-app`:** su `client_ip.rs` usa `eprintln!` y `clippy` lo rechazará: cambiarlo por `tracing::warn!`. `with_request_logs` debe quedar como la capa más externa, después de `behind_trusted_proxies`.
- **L13 (2027-01-01), suite completa con observabilidad.** 98 binarios: 3623 correctas, 1 fallida, 1 ignorada. La fallida (`authn_session_lifecycle`, previa) leía con candado y soltaba la transacción sin cerrarla; bajo carga la limpieza saltaba esa fila. Corregido el ayudante de la prueba; su archivo pasa entero.
- **L14 (2027-01-01, usuario, literal):** «Si, voy a ir con la alternativa de todo en Render; IDW, IDP, DB. Configura lo necesario para poder hacer el despliegue.»
- **L15 (2027-01-01), T-06.** `render.yaml` (válido con el esquema oficial de Render), `docker/caddy/render.caddy`, `scripts/prepare_render.py` y ADR-007. El Caddy de Render y el local comparten `identity.caddy`. Defectos del ejemplo anterior del README: publicaba `/health/*`, porque `respond` corre después de `handle`, y podía tomar la IP de Cloudflare por la del cliente. La imagen del motor no podía leer los Secret Files, que exigen el grupo 1000.
- **L16 (2027-01-01), prueba de T-06 en una réplica local.** Frente TLS que imita a Cloudflare, gateway, motor y PostgreSQL con TLS y un administrador que no es superusuario: roles, arranque, registro de clientes, `authorization` y «Mi cuenta» habilitados, `/health/*` cerrado y la IP del cliente guardada. **Sin verificar en Render:** la cabecera `CF-Connecting-IP`, el rango de la red privada, si el usuario de la base puede crear roles y el envío de correo.
- **L17 (2027-01-01), verificador independiente de T-06.** Corregido: la renovación del certificado llevaba la clave privada al servicio público y la creaba dentro del repositorio; `prepare_render.py` cambiaba contraseñas y claves de una base en uso, y aceptaba URL de correo que el motor rechaza; un comando fallaba en Git Bash; faltaba comprobar una `CF-Connecting-IP` falsa. Sin cambiar: la interfaz se publica sin esperar al motor, así que un cambio de API se publica primero en el motor (ADR-006).
- **L18 (2027-01-01, usuario, literal):** «Si, idp.yimall.co es el dominio definitivo para el IdP». Ya era el valor de `render.yaml`; se cierra la pregunta de ADR-007.
- **L19 (2027-01-02, usuario, literal):** «Acepto la ADR». ADR-007 pasa a `Aceptado`.
- **L20 (2027-01-02), primer despliegue en Render.** Responden el dominio, Caddy, el motor y las claves. El correo daba 535 (credenciales) y después 550: la regla de retransmisión de Google solo admitía IP autorizadas. Resuelto por el usuario. Nuevo `scripts/test_smtp.py`. **Pendiente:** primer administrador e IP del cliente.

Risk: item 5 (despliegue e imágenes) y 2 (secretos).
