# Feature: identity-provider · «Mi cuenta»

- **Objetivo:** que el usuario vea y edite su perfil, cambie su correo y su contraseña, retire accesos y borre su cuenta desde páginas propias.
- **Rama y entrega:** `feat/oidc-ui`, **sin commits** (`AGENTS.md`). Estrategia `ask-on-risk`.
- **Pruebas:** `cargo test` en `apps/identity-provider` con `TEST_DATABASE_URL` hacia `postgres-test`. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

Fuente normativa: SPEC de `identity-and-accounts` v0.12.0 (US-006 a US-009), de `consent-and-grants` v0.4.0 (US-006) y de `authentication` v0.13.0 (US-018). Ante una diferencia manda la SPEC.

- **S1 (FR-020, FR-131, FR-132, BR-018, BR-035).** Las páginas son un cliente OpenID Connect propio con PKCE. La sesión vale lo que su access token y se renueva con la de `authentication`.
- **S2 (FR-021, FR-022).** Ver y editar nombre, apellidos, alias, fecha de nacimiento y teléfono.
- **S3 (FR-023, BR-011).** Cambiar el correo o la contraseña y borrar la cuenta exigen `auth_time` de 300 segundos o menos, y el segundo factor si lo hay.
- **S4 (FR-024 a FR-026, FR-086, FR-101, FR-008, BR-004).** Cambio de correo con código; misma pantalla si el correo es de otra cuenta; aviso al anterior; «no se pudo cambiar el correo; inténtalo con otro».
- **S5 (FR-027 a FR-029, FR-082; FR-101 y FR-103 de `authentication`).** Cambio de contraseña que cierra todas las sesiones con la causa «cambio de contraseña».
- **S6 (FR-030 a FR-033, FR-068, BR-014).** Borrar la cuenta propia, con enlace de cancelación de un solo uso. Abrir el enlace no cancela: hay que confirmarlo. Un administrador no puede borrarse.
- **S7 (FR-133 a FR-135; FR-057 de `consent-and-grants`).** Aplicaciones con acceso. La API de concesiones solo acepta tokens de clientes propios.
- **S8 (NFR-008 a NFR-012).** En español, sin JavaScript, con protección CSRF y sin secretos en registros ni auditoría.

Fuera: US-005 (foto, OQ-017), el autorregistro con pantalla (FR-106 incluido) y los términos (US-016).

### ADR aplicables

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| ADR-002 | Tablas en `idp_identity_and_accounts`; `authorization`, `authentication` y `consent-and-grants` por ACL en proceso |
| ADR-003, ADR-005 | Entidad por tabla; `sea_orm` solo en `infrastructure` |
| ADR-004 | El cierre de sesiones por cambio de contraseña es un suscriptor del outbox |
| IDP-ADR-001 (Propuesto) | No se guardan fotos |

## Tasks

| ID | Tarea | Specs | Estado |
| --- | --- | --- | --- |
| T-01 | Definiciones previas: SPEC, historias e IDP-ADR-001 | todas | hecha |
| T-02 | API de concesiones solo para clientes propios | S7 | hecha |
| T-03 | Dominio, casos de uso y persistencia: perfil, correo, contraseña y borrado propio | S2, S4, S5, S6 | hecha |
| T-04 | Cliente OpenID Connect, sesión y pantallas | S1, S3, S7, S8 | hecha |
| T-05 | Cierre de sesiones por cambio de contraseña y señales | S5 | hecha |
| T-06 | Lista de contraseñas filtradas y consulta de la API | S5 | parcial: falta generar la lista con el archivo público |
| T-07 | Documentación, suite completa y verificador independiente | todas | hecha |

Ruta: inline. Riesgo: ítem 1 (formato del borrado guardado), 2 (sesión y credenciales) y 3 (403 nuevo en la API de concesiones).

## Decisiones (revisar)

- **D-1.** Las páginas son un cliente **público** con PKCE: corren en el mismo proceso que `authorization`, así que un secreto no protegería nada más. Se registran con el protocolo de registro y se configuran con `IDP_ACCOUNT_PAGES_CLIENT_ID`; sin ella no existen.
- **D-2.** La sesión es el access token en una cookie `__Host-`, `HttpOnly`, `Secure` y `SameSite=Lax`. No se guarda nada en la base. El inicio del flujo tampoco: `state`, `nonce` y el verificador de PKCE se derivan de un secreto en otra cookie.
- **D-3.** El token CSRF se deriva del access token: un formulario de otra sesión no vale.
- **D-4.** El enlace de cancelación se guarda como hash en el borrado en curso. Un borrado sin enlace es del administrador: no hace falta otra columna de origen.
- **D-5.** Pedir un correo ocupado guarda un código que no se envía: la pantalla y los errores son los mismos que con uno libre. Ese código no se puede aceptar nunca (ver D-10).
- **D-6.** El código y el nuevo correo se confirman con la sesión, sin exigir otra vez los 300 segundos: se exigen al **iniciar** el cambio (FR-023), y el código vale 10 minutos.
- **D-7.** La lista local se consulta antes que la API: si ya conoce la contraseña, no se llama fuera.
- **D-8.** La limpieza borra a las 24 horas los cambios de correo sin confirmar: pueden guardar el correo de otra persona.
- **D-9.** Las lecturas de «Mi cuenta» no toman candados; las escrituras toman, en orden, el de administradores (solo al borrar) y el de los correos.
- **D-10.** Un código de cambio de correo nace sin valor y solo se activa cuando su envío terminó bien. Pasado el límite, con un envío fallido o con un correo ocupado, no hay código que adivinar.
- **D-11.** El cierre por cambio de contraseña lleva el instante del cambio: solo cierra lo autenticado hasta 5 segundos después (margen para un inicio de sesión que ya había comprobado la contraseña anterior). Un aviso tardío o repetido no cierra las sesiones nuevas.
- **D-12.** Si el correo de una cuenta cambia mientras otra operación espera su candado, esa operación falla y se reintenta.

## Log

- **L1 (2027-01-01, usuario, literal):** «Ya hice el commit, continua con Mi cuenta y todas sus definiciones pendientes previamente»
- **L2 (2027-01-01), respuestas del usuario:** sesión «Atada a la de Yimall»; foto: «Vamos a utilizar un object store, pero para el MVP inicial no tenemos uno definido asi que la foto de perfil no se guardara. Sin embargo define la ADR que queda en proposed.»; aplicaciones «Incluirla y cerrar R-01»; contraseñas filtradas «Lista pública recortada».
- **L3 (2027-01-01), pruebas.** `tests/identity_my_account.rs` (20 flujos, en memoria y PostgreSQL, con el cliente OpenID Connect simulado), `tests/authz_app/account_pages.rs` (flujo real en la aplicación compuesta) y casos nuevos en `consent_use_cases.rs` y `authn_logout.rs`. Se observó RED solo en la limpieza de los cambios de correo; en el resto, las pruebas se escribieron después del código.
- **L4 (2027-01-01), cambio de comportamiento pedido.** `GET` y `DELETE /consent/grants` responden 403 a los tokens de clientes de terceros (FR-057). Dos pruebas de `authz_app/consent.rs` usaban un token de tercero y ahora usan uno propio.
- **L5 (2027-01-01), verificador independiente.** Un bloqueante: alternando dos correos se obtenían códigos nuevos sin límite y se podía verificar un correo ajeno (D-10). Además: un aviso repetido cerraba sesiones nuevas (D-11), el aviso de seguridad podía perderse si `authorization` tardaba (ahora sale antes) y una operación podía escribir con el candado de un correo anterior (D-12). Se observó RED en los tres con decisión propia; el orden del aviso no tiene prueba.
- **L6 (2027-01-01), cierre.** Suite completa: 3590 correctas, 1 fallida, 1 ignorada; la fallida (`authn_notifications::a_notice_that_does_not_answer_does_not_hold_the_flow`, mide reloj real) se repitió aislada tres veces. `clippy` y `fmt` limpios. Segunda revisión del verificador: hallazgos 1, 2 y 4 cerrados; el 3 también, porque el envío del aviso ya se limita a 2 segundos.
- **Pendiente:** generar la lista de contraseñas filtradas (T-06); probar las páginas en un navegador real. Caso límite sin cubrir: un inicio de sesión que ya comprobó la contraseña anterior y completa el segundo factor más de 5 segundos después del cambio conserva su sesión.
