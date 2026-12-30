# Feature: identity-provider · consent-and-grants (implementación)

- **Objetivo:** implementar el contexto `consent-and-grants` (esquema `idp_consent_and_grants`) y sustituir el consentimiento provisional de `authorization`. Fuente normativa: `docs/brain/identity-provider/consent-and-grants/SPEC.md` v0.3.1 y sus 13 US.
- **Rama y entrega:** `feat/consent-and-grants`; **sin commits** (`CLAUDE.md`: todo cambio lo revisa y confirma una persona). Estrategia de entrega: `ask-on-risk`, solo si se pide publicar.
- **Pruebas:** `cargo test` con `TEST_DATABASE_URL` contra un PostgreSQL 17 efímero. Espejo Engram: **PENDIENTE** (herramientas Engram no disponibles en la sesión).

## Specs

La SPEC es la fuente; aquí solo se agrupa. Ante una diferencia manda la SPEC.

| ID | Requisito | FR |
| --- | --- | --- |
| S1 | Decisión de consentimiento: `concedido` (scopes, claims), `requerido` o `cliente_no_activo`; de solo lectura | FR-001 a FR-008, FR-044, FR-046 |
| S2 | Pantalla de consentimiento: qué se lee, qué se muestra y cuándo sale la página de error | FR-010 a FR-017, FR-022, FR-045 |
| S3 | Aceptar y rechazar; la primera decisión es definitiva; concurrencia por unión | FR-018 a FR-020, FR-023 |
| S4 | Lectura del resultado por id: `aceptado`, `rechazado`, `sin_decisión`, `no_encontrado` | FR-021, FR-053 |
| S5 | Una concesión por par (`sub`, `client_id`), solo de clientes `tercero`, sin vencimiento | FR-024, FR-025 |
| S6 | API del usuario final: listar y revocar las suyas | FR-026 a FR-030, FR-047 |
| S7 | API de administración: consultar y revocar concesiones | FR-031 a FR-034, FR-047 |
| S8 | Revocar elimina la concesión y avisa a `authorization` con reintentos | FR-035 a FR-037 |
| S9 | Avisos de cuentas y clientes, idempotentes | FR-038 a FR-043, FR-051, FR-052 |
| S10 | Auditoría inmutable y su consulta | FR-048 a FR-050, NFR-009 |
| S11 | Publicación por outbox, consulta de pertenencia y cabeceras comunes | FR-054 a FR-056 |
| S12 | CSRF, CSP sin scripts, sin marcos, sin JavaScript, en español, sin secretos en logs ni auditoría, p95 | NFR-001, NFR-002, NFR-004 a NFR-010 |

Fuera: FR-009 y US-012 (flujo de dispositivo, bloqueado por OQ-001), PROP-001 a PROP-003.

## ADR aplicables y cumplimiento

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Rust; sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| ADR-002 | Esquema propio `idp_consent_and_grants` con su `seaql_migrations`; sin `FOREIGN KEY`, `JOIN` ni vistas entre esquemas; consultas sin `FOR UPDATE`; el resto de contextos, por ACL o eventos |
| ADR-003 | `sea_orm` solo en `consent_and_grants/infrastructure/postgres` |
| ADR-004 | Outbox propio en la misma transacción que la concesión y la auditoría; relay en proceso; suscriptores estáticos; los avisos entrantes registran su identificador en el esquema propio |
| ADR-005 | Entidad SeaORM por tabla; cada SQL a mano lleva su justificación |

No hay ADR propias del Identity Provider.

## Decisiones tomadas sin el usuario (revisar)

| ID | Decisión |
| --- | --- |
| C-01 | El contexto se habilita junto con `authorization` (`IDP_AUTHZ_RESOURCE_SERVERS`): sin él no hay solicitudes, tokens ni introspección. No hay variables de entorno nuevas. |
| C-02 | Rutas: `GET` y `POST /consent/requests/{id}` (pantalla y decisión), `GET /consent/grants` y `DELETE /consent/grants/{client_id}` (usuario final), `GET /admin/consent/grants`, `DELETE /admin/consent/grants/{sub}/{client_id}` y `GET /admin/consent/audit-events` (administración). La SPEC no fija ninguna. |
| C-03 | **Audiencia de los access tokens.** La SPEC solo pide que la introspección los declare activos. Las dos API exigen además que `aud` incluya el emisor, como `userinfo` y `/admin/tokens` de `authorization`: un token dirigido a un resource server no sirve aquí. |
| C-04 | Tras la decisión, el navegador vuelve a `authorization` con una página que lleva `meta refresh` y un enlace, no con un 303: `form-action 'self'` corta la cadena de redirecciones de un formulario hacia el `redirect_uri` (mismo motivo que D-16 de `authorization`). |
| C-05 | Si al abrir la pantalla no queda nada por aceptar (otra pestaña ya lo concedió, o el cliente pasó a `propio`), se redirige a `/authorize/resume/{id}`, que vuelve a pedir la decisión. Si la solicitud ya tiene resultado, se redirige a `/authorize/consent/{id}`. |
| C-06 | Si tras excluir `offline_access` no queda ningún scope, la decisión es `concedido` sin scopes y `authorization` responde `access_denied`: una concesión no puede nacer sin scopes (sección 12) y no habría nada que mostrar. |
| C-07 | El id de la solicitud pendiente se guarda solo como SHA-256 (NFR-010; igual que en `authorization`). |
| C-08 | El aviso de revocación a `authorization` es un suscriptor del outbox propio: la política del relay es la de FR-036 (1 s, el doble hasta 5 min, sin límite). `authorization` no distingue la causa (FR-136 de ese contexto): viaja en el evento, no en la llamada. |
| C-09 | Un cliente `propio` al aceptar guarda el resultado, pero no una concesión (FR-024). |
| C-10 | Los avisos de cliente se aplican por lotes confirmados, y solo sobre lo que falta por cambiar, con un límite de 10 s por entrega: un cliente con muchas concesiones progresa en cada reintento. |
| C-11 | Un recorte no avisa a `authorization`: FR-035 solo nombra revocaciones. El código y el refresco ya se recortan a los scopes registrados. |
| C-12 | Un scope o claim sin descripción registrada se muestra con su nombre y un texto genérico; nunca se oculta. Un nombre de claim vacío, con caracteres de control o de más de 256 caracteres no se muestra ni se concede. |
| C-13 | `consent-and-grants` lo construye y lo posee `app::Authorization`, porque se habilitan juntos (C-01). `serve` registra sus avisos y lanza su relay y su purga. |
| C-14 | Las descripciones de scopes y claims son una tabla constante en el código, no configuración externa. Una prueba exige que estén todos los scopes del catálogo y los claims de OIDC Core 5.1. |
| C-15 | La cookie CSRF es `SameSite=Lax`, no `Strict`: el navegador llega a la pantalla por redirecciones que empezó otro sitio. Se exigen además `Origin` propio (o `null` con `Sec-Fetch-Site: same-origin`) y el campo oculto. |
| C-16 | El logotipo se carga desde el origen del cliente (`img-src` con ese origen) y solo si es `https`. Consecuencia: ese servidor ve la IP del usuario al abrir la pantalla. |
| C-17 | Un parámetro de consulta repetido es inválido; uno desconocido se ignora. Más de una cabecera `Authorization` no autentica a nadie. |
| C-18 | Purga de resultados vencidos cada 5 minutos, constante. Los avisos ya aplicados se conservan sin purga (son pequeños y evitan repetirlos). |
| C-19 | Volver a aceptar algo ya cubierto no deja evento de auditoría de la concesión: no cambió. |
| C-20 | **La decisión es solo de quien vio la pantalla** (la SPEC no lo dice; BR-015 solo liga el resultado al id). `authorization` permite que otra cuenta del mismo navegador se autentique en una solicitud abierta. Por eso el formulario lleva `shown_to` (resumen del id de la solicitud y el `sub`), el resultado guarda el `sub` y `authorization` lo lee indicando el suyo. Si no coincide: página de error o `no_encontrado`, sin guardar nada. Conviene llevarlo a la SPEC. |
| C-21 | El suscriptor que avisa a `authorization` recuerda los eventos ya entregados (ADR-004) en `applied_notices`, sin transacción abierta mientras espera la respuesta. |
| C-22 | Al bajar un cliente a `tercero`, los scopes registrados se leen después del bloqueo, no antes. |

## Riesgos conocidos (para el usuario)

| ID | Riesgo |
| --- | --- |
| R-01 | **BR-012.** La API del usuario acepta cualquier access token suyo dirigido al Identity Provider, sea cual sea el cliente que lo obtuvo. Un cliente de terceros con `openid` puede listar y revocar **todas** las concesiones del usuario. Es lo que pide la SPEC; restringirlo (un scope propio o solo clientes propios) requiere cambiarla. |
| R-02 | El aviso de revocación es asíncrono: si se retrasa y el usuario vuelve a consentir antes, también revoca los tokens nuevos. Falla cerrado: el usuario debe iniciar de nuevo el flujo. |
| R-03 | Un resultado `aceptado` que se lee después de revocar la concesión todavía emite el código. La ventana es la vida de la solicitud pendiente. |
| R-04 | Si una cuenta se borra mientras conserva una sesión válida, una aceptación simultánea podría crear una concesión tras el aviso. Hoy no hay emisor de ese aviso. |
| R-05 | Un fallo pasajero al avisar a este contexto retiene los eventos posteriores del mismo cliente en el outbox de `client-registry` (D-3 de `identity-provider-client-registry-spec-gap.md`). |
| R-06 | La pantalla y los avisos consultan `client-registry` con un bloqueo consultivo tomado (máximo 2 s por consulta). Es necesario para que una revocación simultánea no se pierda; con esa dependencia caída, otras decisiones del mismo usuario y cliente esperan ese tiempo. |
| R-07 | Si `authorization` se deshabilita con concesiones guardadas, los avisos de `client-registry` de ese período no llegan. Un cliente revocado sigue sin poder obtener códigos, porque su estado se consulta en cada decisión. |
| R-08 | La pantalla no dice con qué cuenta se está aceptando. La SPEC no lo pide; con varias cuentas abiertas ayudaría mostrarlo. |

## Tasks

| ID | Tarea | Specs | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Dominio: valores, agregado de concesión, resultado, eventos de auditoría y puertos de escritura | S1, S3, S5, S10 | inline | hecha |
| T-02 | Aplicación: decisión, pantalla, decisión del usuario, resultado, API, avisos, pertenencia y publicación | S1 a S11 | inline | hecha |
| T-03 | Memoria y PostgreSQL (esquema, entidades, outbox, purga) y contrato de almacenamiento | S3, S5, S9, S10, S11 | inline | hecha |
| T-04 | Interfaz: pantalla, página de error y las dos API | S2, S3, S6, S7, S10, S12 | inline | hecha |
| T-05 | Integración: ACL, `serve`, sustitución del consentimiento provisional, avisos de `client-registry`, copia central y pertenencia | S1, S8, S9, S11 | inline | hecha |
| T-06 | Pruebas de extremo a extremo en memoria y PostgreSQL, concurrencia, fallo cerrado y rendimiento | S1 a S12 | inline | hecha |
| T-07 | Documentación, ODD relacionadas, contraste con los ADR y verificación independiente | todas | verificación delegada (riesgo 2 y 4) | hecha, con los pendientes de L6 |

Ruta inline: cada tarea depende de la anterior; no hay unidades paralelas que justifiquen un escritor aparte.

## Log

- **L1 (2026-12-30), petición literal del usuario:** «Actua como senior fullstack engineer. Implementa toda el contexto de consent-and-grants alineado con lo definido en la documentación y los pendiente en las ODD. Determina detalles técnicos y en caso de haber variaciones en la implementación, dejalos anotados en la ODD correspondiente. Por este loop trabaja sin mi supervisión, estaré haciendo otros temas.»
- **L2 (2026-12-30):** leídos completos la SPEC, las 13 US y ADR-001 a ADR-005. US-013 sigue en `draft`: se implementa porque FR-054 a FR-056 son parte de la SPEC, sin cambiar su estado. US-012 sigue bloqueada.
- **L3 (2026-12-30), pruebas primero:** RED **no observado** en dominio, casos de uso, almacenamiento e interfaz: el código y sus pruebas se escribieron juntos. Se compensa con comprobaciones por mutación (L6). En la corrección de L4 sí se observó RED.
- **L4 (2026-12-30), verificador independiente (solo lectura):** ADR-001, 002, 003 y 005 cumplen; ADR-004, parcial. Hallazgos y tratamiento:
	- **F1, seguridad, corregido (C-20).** Con dos cuentas en un navegador, el «Permitir» de una persona podía guardar una concesión y emitir un código para la otra. RED: `a_consent_is_only_of_the_user_who_gave_it` falló en memoria y en PostgreSQL (200 en lugar de 400). GREEN tras ligar el formulario y el resultado al `sub`.
	- **F2, ADR-004, corregido (C-21).** El suscriptor de revocación no descartaba eventos repetidos.
	- **F3, corregido en parte (C-22);** el resto queda como R-06 y R-07.
	- **F4, corregido:** prueba de que ni la auditoría ni lo publicado contienen identificadores de solicitud, tokens o cookies, y medición de rendimiento ejecutada.
	- El verificador no volvió a revisar las correcciones.
- **L5 (2026-12-30), rendimiento** (500 solicitudes a 50 por segundo, PostgreSQL local, compilación de depuración; `cargo test --test authz_app -- --ignored --nocapture at_fifty`): p95 de 5,2 ms en la vuelta que incluye la decisión (NFR-001: 50 ms), 4,9 ms en la pantalla y 12,8 ms al aceptar (NFR-002: 200 ms). Es una referencia local, no una medición del entorno de producción.
- **L6 (2026-12-30), cierre:**
	- **Suite completa con PostgreSQL:** 3448 superadas y 1 fallida (dato de ejemplo inválido en una prueba de `client_registry/infrastructure/consent_acl.rs`). Corregida y repetida sola con éxito; la suite completa no se repitió después. `fmt` y `clippy -D warnings`, limpios.
	- **Mutaciones:** las pruebas detectan 15 protecciones retiradas a propósito (cliente activo, `prompt=consent`, cobertura, vencimiento, sesión, primera decisión, usuario de la pantalla y del resultado, CSRF, audiencia, bloqueos de la decisión, avisos repetidos y revocación de tokens). **Sin comprobar por mutación:** rechazo del token de un cliente, segunda lectura del cliente tras el bloqueo, y los bloqueos por cliente y por par por separado.
	- **Fallo ajeno, previo:** las pruebas de PostgreSQL de `authorization` pueden trabarse entre sí si comparten base, porque sus bloqueos consultivos usan la misma clave en todos los esquemas temporales. En producción hay un solo esquema. Se evitó con una base por grupo.
	- **Pendiente:** revisión nativa (requiere consentimiento del usuario); segunda revisión independiente de las correcciones de L4; espejo Engram; retirar a mano `provisional_consent.rs` (tras adaptar `tests/authz_resume.rs`) y `tests/client_registry_zz_red.rs`; NFR-003 y revisión manual de accesibilidad; FR-009 y US-012 (OQ-001); emisor de los cambios de estado de cuenta.
