# Interventoría N.º 001 (`AUDIT-001`) — Evaluación Inicial de Arquitectura, Documentación e Implementación

## Ficha Técnica y Trazabilidad

| Campo | Valor |
| --- | --- |
| **N.º de interventoría** | `AUDIT-001` |
| **Fecha de realización** | `2026-12-06` |
| **Rol** | Arquitecto de Software Senior / Interventor Técnico |
| **Alcance evaluado** | Documentación global, gobernanza y `apps/identity-provider` |
| **Commit evaluado** | `b44da2c` |
| **Dictamen general** | **Favorable en diseño táctico DDD/Hexagonal/TDD; condicionado en arquitectura macro, integración multi-contexto y operación** |
| **Próximo hito de control** | Previo a implementar el 2.º Bounded Context del Identity Provider |

---

## Dictamen Ejecutivo

El repositorio de **Yimall** exhibe una madurez inusualmente alta en ingeniería de requisitos (*Spec-First*) y diseño táctico dentro de su primer contexto implementado (`client_registry` en [apps/identity-provider](../../apps/identity-provider/README.md)). El modelo de dominio en Rust respeta de manera estricta la inversión de dependencias, protege invariantes mediante *Value Objects* sin *setters* públicos, separa creación de rehidratación, elimina el uso de `unsafe` y `.unwrap()`/`.expect()` en producción, y respalda su comportamiento con una suite robusta de pruebas de contrato.

Sin embargo, el **dictamen es condicionado** para escalar hacia un sistema multi-contexto y productivo. Antes de iniciar la codificación del segundo *Bounded Context* del Identity Provider, deben resolverse **tres bloqueantes estructurales**:

1. **Aislamiento multi-contexto en base de datos y composición**: las tablas `audit_events` y `schema_migrations` residen sin aislamiento en el esquema `public` de PostgreSQL y el arranque ([main.rs](../../apps/identity-provider/src/main.rs) / [app.rs](../../apps/identity-provider/src/app.rs)) está acoplado directamente a `client_registry`, lo que provocará colisiones al incorporar el siguiente contexto.
2. **Vectores operativos de denegación de servicio y contención en `client_registry`**: la resolución HTTP remota de `jwks_uri` ocurre antes de contabilizar el límite de intentos por IP en el registro abierto, y las operaciones de solo lectura (`GetClientConfiguration` y `VerifyClientSecret`) adquieren bloqueos exclusivos `SELECT ... FOR UPDATE`.
3. **Brecha de verificación real de infraestructura y entrega**: las 29 pruebas de contrato contra PostgreSQL se omiten silenciosamente cuando no hay base activa, no existe pipeline de CI/CD, y el [Dockerfile](../../apps/identity-provider/Dockerfile) declara una versión inexistente del compilador (`RUST_VERSION=1.100.0`) sobre una imagen base fuera de soporte (`alpine:3.18`).

---

## 1. Evaluación de la Documentación como Punto Inicial y Relevancias Faltantes

### 1.1 Estructura documental vigente

El proyecto organiza su conocimiento bajo cuatro pilares diferenciados:

- **Especificaciones normativas (`docs/brain/`)**: estructuradas con enfoque *Spec-First* alineado con **ISO/IEC/IEEE 29148**, redacción no ambigua mediante patrones **EARS** en español, historias de usuario bajo criterios **INVEST** con escenarios **Gherkin**, y matrices de trazabilidad bidireccional que totalizan **475 requisitos funcionales (`FR`)** distribuidos en 5 contextos especificados del Identity Provider (`client-registry`, `identity-and-accounts`, `authentication`, `authorization` y `key-management`), además de las especificaciones de `trucker` y el espacio preliminar de `resource-server`.
- **Identidad corporativa (`docs/brand/`)**: submódulo Git dedicado a activos de marca, tipografía, paleta cromática y lineamientos visuales.
- **Gobernanza de desarrollo ([CLAUDE.md](../../CLAUDE.md) / [AGENTS.md](../../AGENTS.md))**: convenciones transversales, stack global de persistencia (`Postgres lts`) y reglas operativas no negociables para colaboradores y agentes de IA.
- **Trazabilidad operativa de tareas (`odd/tasks/`)**: bitácoras de implementación por funcionalidad bajo el flujo *Organic Driven Development* (ODD).

### 1.2 Relevancias faltantes, asimetrías y contradicciones detectadas

| # | Categoría | Evidencia y rutas relativas | Impacto arquitectónico |
| --- | --- | --- | --- |
| 1 | **Vacío de visión macro y ausencia de modelo C4** | [README.md](../../README.md) raíz contiene solo 3 líneas y [docs/brain/resource-server/README.md](../brain/resource-server/README.md) carece de definición funcional/técnica. No existe diagrama C4 (Contexto ni Contenedores) que articule Yimall Marketplace ([docs/brand/README.md](../brand/README.md)), Trucker ([docs/brain/trucker/SPEC.md](../brain/trucker/SPEC.md)), `identity-provider` y `resource-server`. | Impide comprender fronteras de confianza, topología de red, flujos de tokens entre aplicaciones y propiedad de datos a escala ecosistema. |
| 2 | **Deriva entre especificación e implementación (`client-registry`)** | [docs/brain/identity-provider/client-registry/SPEC.md](../brain/identity-provider/client-registry/SPEC.md) está en versión `v0.8.1`, mientras que [apps/identity-provider/README.md](../../apps/identity-provider/README.md) implementa hasta `v0.3.1`. Quedan sin implementar: `v0.4` (firma `EdDSA` y cifrado JWE), `v0.5` (`http` loopback/confidencial en `post_logout_redirect_uris`, `FR-093`), `v0.6` (códigos de error administrativos detallados, `BR-022`), `v0.7` (gobierno del scope `offline_access`, `BR-021`) y `v0.8` (metadatos de *step-up MFA* según RFC 9470, `FR-096`). | Otros contextos consumidores (`authorization`, `authentication`, `key-management`) asumirán contratos de cliente (`v0.8.1`) que el código actual (`v0.3.1`) aún rechaza o desconoce. |
| 3 | **Contradicción declarativa en capa de persistencia** | [docs/brain/identity-provider/README.md](../brain/identity-provider/README.md) declara `SeaORM` como ORM oficial del servicio, pero [apps/identity-provider/Cargo.toml](../../apps/identity-provider/Cargo.toml) implementa SQL nativo síncrono mediante `postgres` + pool `r2d2` ejecutado vía `spawn_blocking`. | Desorienta a nuevos desarrolladores y agentes al implementar el 2.º contexto, generando riesgo de mezclar stacks de acceso a datos incompatibles. |
| 4 | **Contextos en 0 bytes, defecto editorial y configuración desalineada** | [consent-and-grants/SPEC.md](../brain/identity-provider/consent-and-grants/SPEC.md) está vacío (0 bytes) y bloquea la pregunta abierta `OQ-014` de autorización; [audit-and-security/SPEC.md](../brain/identity-provider/audit-and-security/SPEC.md) está vacío (0 bytes) y ni siquiera figura en [docs/brain/identity-provider/README.md](../brain/identity-provider/README.md); en [authorization/SPEC.md](../brain/identity-provider/authorization/SPEC.md) las preguntas abiertas `OQ-014..016` están incrustadas por error dentro de la tabla de casos borde; y [apps/identity-provider/.env.example](../../apps/identity-provider/.env.example) define variables `DB_*` que [config/mod.rs](../../apps/identity-provider/src/client_registry/infrastructure/config/mod.rs) jamás lee (espera prefijo `IDP_*`). | Bloquea decisiones de consentimiento en OAuth 2.0, deja indefinido si auditoría es contexto propio o transversal, y provoca fallos de configuración al levantar entornos locales. |
| 5 | **Decisiones de arquitectura encerradas fuera de ADRs** | No existe directorio `docs/adr/`. Las 66 decisiones técnicas (`D-1..D-66`) tomadas durante `client_registry` viven únicamente dentro de la bitácora operativa [odd/tasks/identity-provider-client-registry.md](../../odd/tasks/identity-provider-client-registry.md). | Dificulta descubrir decisiones transversales (hashing, TLS, política de errores, reloj, persistencia) que deben regir en el resto de contextos del IdP. |
| 6 | **Ausencia de contratos ejecutables, STRIDE y Runbooks** | No existen especificaciones OpenAPI 3.1 ni esquemas AsyncAPI para eventos de dominio, falta un Modelo de Amenazas formal (STRIDE) para un componente crítico de identidad, y no hay *runbooks* de rotación/revocación de emergencia o recuperación. | Incrementa el riesgo de regresiones de seguridad e interoperabilidad HTTP/eventos y deja sin procedimiento documentado la respuesta ante incidentes. |

---

## 2. Arquitectura General y Proceso de Construcción

### 2.1 Arquitectura a nivel ecosistema y aplicación

A escala macro, **Yimall** se proyecta como un ecosistema multi-aplicación con persistencia estandarizada sobre **PostgreSQL LTS**, donde cada aplicación en `apps/<app>/` define su stack específico y se comunica mediante protocolos estándares (OAuth 2.0 / OpenID Connect hacia `identity-provider` y consumo de APIs protegidas en `resource-server`).

A escala de `apps/identity-provider`, el servicio adopta el patrón de **Monolito Modular en Rust (edición 2024)** estructurado con **Arquitectura Hexagonal (Ports & Adapters)** y **DDD táctico**:

| Capa | Responsabilidad observada en `apps/identity-provider` | Elementos destacados |
| --- | --- | --- |
| `shared_kernel` | Primitivas transversales libres de lógica de un contexto particular. | `Timestamp`, `Bearer`, comparación en tiempo constante, categorías base de error y macro `opaque_secret!` que redacta secretos en `Debug`/`Display`. |
| `domain` | Núcleo puro sin dependencias de HTTP, serialización externa ni base de datos. | Más de 15 *Value Objects* validados en construcción, agregados (`Client`, `InitialAccessToken`) sin *setters* públicos, y separación explícita entre **creación** (`validate` / `register`, aplica reglas vigentes y emite eventos) y **rehidratación** (`from_primitives` / `restore`, reconstruye registros históricos válidos sin corromper lecturas ante cambios de política). |
| `application` | Casos de uso bajo enfoque **CQRS-lite** y coordinación transaccional. | Escrituras coordinadas por `UnitOfWork`, proyección atómica de `AuditEvent` dentro de la misma transacción local, extracción de eventos de dominio (`pull_events`) y despacho posterior al *commit* hacia el puerto `EventPublisher` (`EventBus`). |
| `infrastructure` | Implementación concreta de puertos secundarios e invariantes de red/persistencia. | Adaptadores equivalentes en memoria y PostgreSQL, migrador con bloqueo distribuido `pg_advisory_lock`, criptografía de sistema y cliente HTTP `jwks_http` con defensa anti-SSRF libre de TOCTOU (resolución DNS validada contra rangos privados/loopback y fijada directamente al socket). |
| `interface/http` | Adaptador primario sobre Axum restringido a transporte TLS. | Separación por superficie (RFC 7591/7592 pública/configuración vs endpoints administrativos) con un único punto de traducción de `DomainError` a códigos y cuerpos HTTP. |

### 2.2 Proceso de construcción e ingeniería de calidad

El flujo aplicado responde a la secuencia **Spec-First → ODD → TDD**:

1. **Spec-First**: diseño previo de reglas de negocio (`BR`), requisitos funcionales (`FR`) con EARS e historias Gherkin verificables en `docs/brain/`.
2. **ODD (*Organic Driven Development*)**: descomposición trazable de unidades de trabajo y decisiones en `odd/tasks/`.
3. **TDD y blindaje estático en Rust**: **755 pruebas automatizadas**, suite de contratos compartidos (`tests/storage_contract`) que valida semántica idéntica entre adaptadores en memoria y PostgreSQL, **0 bloques `unsafe`** y **0 llamadas a `.unwrap()` o `.expect()`** en rutas de producción.

---

## 3. Evaluación frente a Buenas Prácticas y Riesgos Detectados

### 3.1 Veredicto técnico y nota estratégica *Build vs. Buy*

Desde la ingeniería de software, la implementación táctica de `client_registry` cumple un estándar sobresaliente de limpieza hexagonal y seguridad defensiva en memoria. Desde la arquitectura empresarial, construir y operar un **Identity Provider OAuth 2.0 / OIDC propio** implica asumir internamente una superficie crítica de criptografía, gestión de sesiones, mitigación de abuso y cumplimiento de múltiples RFCs (6749, 6750, 7591, 7592, 7636, 9470, OIDC Core). **Recomendación estratégica**: mantener estrictamente acotado el alcance MVP a las necesidades reales de Yimall, evitando incorporar extensiones OIDC/OAuth opcionales hasta consolidar la cadena completa de autenticación y emisión de tokens en producción.

### 3.2 Matriz de hallazgos y riesgos técnicos por severidad

| Severidad | ID | Hallazgo técnico y evidencia | Riesgo operativo / arquitectónico |
| --- | --- | --- | --- |
| **[ALTO]** | `R-01` | En [register_client.rs](../../apps/identity-provider/src/client_registry/application/register_client.rs), la validación y descarga remota de `jwks_uri` se ejecuta **antes** de verificar y registrar el intento en `RegistrationAttemptLog` por IP. | **Amplificación DoS / agotamiento de recursos**: un atacante sin credenciales en registro abierto puede forzar peticiones salientes TLS/DNS repetidas sin quedar bloqueado previamente por la cuota por IP. |
| **[ALTO]** | `R-02` | `GetClientConfiguration` ([get_client_configuration.rs](../../apps/identity-provider/src/client_registry/application/get_client_configuration.rs)) y `VerifyClientSecret` ([internal_lookup.rs](../../apps/identity-provider/src/client_registry/application/internal_lookup.rs)) abren transacciones que ejecutan `SELECT ... FOR UPDATE` pese a no mutar el agregado. | **Contención severa en base de datos**: `VerifyClientSecret` se invocará en cada canje de token (`POST /token`) de clientes confidenciales, serializando innecesariamente autenticaciones concurrentes de un mismo `client_id`. |
| **[ALTO]** | `R-03` | Las migraciones crean `audit_events` y `schema_migrations` en el esquema global `public`, mientras que [main.rs](../../apps/identity-provider/src/main.rs) y [app.rs](../../apps/identity-provider/src/app.rs) instancian directamente rutas y estado de `client_registry`. | **Colisión estructural entre contextos**: al añadir `key-management` o `identity-and-accounts`, sus migraciones e historiales de auditoría chocarán en `public` y degradarán las fronteras del monolito modular. |
| **[ALTO]** | `R-04` | Las **29 pruebas de PostgreSQL** hacen *skip* silencioso si no existe variable de entorno de pruebas; no hay pipeline CI/CD; y [Dockerfile](../../apps/identity-provider/Dockerfile) fija `RUST_VERSION=1.100.0` (inexistente) y `alpine:3.18` (EOL). | **Falsa sensación de cobertura e imposibilidad de despliegue**: el adaptador SQL real puede sufrir regresiones sin romper `cargo test` local y el contenedor productivo no puede construirse de forma limpia ni segura. |
| **[MEDIO]** | `R-05` | El pool PostgreSQL conecta mediante `NoTls` y el binario cae silenciosamente al almacén volátil en memoria cuando `IDP_DATABASE_URL` no está definida. | **Exposición en tránsito y pérdida silenciosa de datos**: en producción, una omisión de `IDP_DATABASE_URL` (por ejemplo, al usar por error `DB_*` de `.env.example`) arrancaría el IdP perdiendo todos los clientes registrados al reiniciar. |
| **[MEDIO]** | `R-06` | Ausencia de `tracing` estructurado, endpoints `/healthz` y `/readyz`, apagado elegante (*graceful shutdown*), paginación en listados administrativos y purga de `registration_attempts`. | **Ceguera operativa y degradación progresiva**: los orquestadores no pueden drenar conexiones activas sin cortar transacciones en vuelo y la tabla `registration_attempts` crecerá indefinidamente. |
| **[MEDIO]** | `R-07` | DTOs en `application/dto` acoplan atributos `serde` específicos del formato JSON de RFC 7591; [metadata.rs](../../apps/identity-provider/src/client_registry/domain/client/metadata.rs) y [aggregate.rs](../../apps/identity-provider/src/client_registry/domain/client/aggregate.rs) superan 1300 líneas; y [migrations.rs](../../apps/identity-provider/src/client_registry/infrastructure/postgres/migrations.rs) conserva el identificador residual `trucker` en `MIGRATION_LOCK_KEY`. | **Fricción de mantenimiento y riesgo de colisión de lock**: si otro servicio comparte instancia lógica o convención copiada de migración, el *advisory lock* refleja otro dominio y los archivos monolíticos dificultan revisiones acotadas. |

---

## 4. Plan de Recomendaciones de Interventoría (`P0`, `P1`, `P2`)

### Prioridad `P0` — Bloqueantes obligatorios antes de implementar el 2.º Bounded Context

- [ ] **P0.1 — Aislamiento de esquemas PostgreSQL por Bounded Context**: migrar la persistencia y tabla `schema_migrations` de `client_registry` a su propio esquema dedicado (`CREATE SCHEMA IF NOT EXISTS client_registry`) y corregir `MIGRATION_LOCK_KEY` con identidad exclusiva del contexto. *(Actualización 2026-12-07)*: por [ADR-002](../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) y [ADR-003](../adr/ADR-003-use-seaorm-in-rust-backend-services.md) (`Aceptados`), el esquema obligatorio sigue la convención `<app>_<contexto>` (**`idp_client_registry`**) y su persistencia y migraciones deben migrarse a `SeaORM` (`sea-orm-migration`) antes del 2.º contexto.
- [ ] **P0.2 — Refactorización del *Composition Root* y contrato `EventBus` interno**: desacoplar `app.rs` y `main.rs` para componer múltiples contextos independientes y promover en `shared_kernel` la abstracción del `EventBus` de eventos de dominio (preparada para evolucionar a *Transactional Outbox*) junto con la convención de puertos ACL para consultas síncronas entre contextos.
- [ ] **P0.3 — Corrección del orden de *rate limiting* en `RegisterClient`**: evaluar y contabilizar la cuota por IP en `RegistrationAttemptLog` **antes** de realizar cualquier resolución DNS/HTTP hacia `jwks_uri`.
- [ ] **P0.4 — Eliminación de `SELECT ... FOR UPDATE` en lecturas puras**: ejecutar `GetClientConfiguration` y `VerifyClientSecret` sobre puertos o sesiones de lectura sin bloqueo de fila.
- [ ] **P0.5 — Arranque seguro (*fail-fast*) y alineación de variables de entorno**: exigir `IDP_DATABASE_URL` por defecto (permitiendo memoria solo bajo bandera explícita como `IDP_STORAGE=memory` para desarrollo/tests) y alinear [apps/identity-provider/.env.example](../../apps/identity-provider/.env.example) con `config/mod.rs`.
- [ ] **P0.6 — Reparación de `Dockerfile` y verificación PostgreSQL en CI**: actualizar `RUST_VERSION` a la versión estable real compatible con Rust 2024 y base Alpine vigente, e implementar pipeline CI que ejecute `cargo fmt --check`, `cargo clippy -- -D warnings` y la totalidad de pruebas incluyendo las **29 pruebas contra PostgreSQL real** sin *skip*.

### Prioridad `P1` — Alineación normativa, observabilidad y secuencia del resto del IdP

- [ ] **P1.1 — Reconciliación `SPEC v0.8.1` vs implementación `v0.3.1` en `client-registry`**: implementar el delta pendiente (`v0.4..v0.8`: `EdDSA`/JWE, `FR-093`, `BR-022`, `BR-021`, `FR-096`) o declarar explícitamente la matriz de versiones soportadas antes de integrar `authorization`.
- [ ] **P1.2 — Saneamiento documental en `docs/brain/` y `README.md` raíz**: actualizar `SeaORM` a SQL nativo en [docs/brain/identity-provider/README.md](../brain/identity-provider/README.md); redactar [consent-and-grants/SPEC.md](../brain/identity-provider/consent-and-grants/SPEC.md); definir o retirar formalmente `audit-and-security` (consolidando auditoría por contexto + eventos); reubicar `OQ-014..016` fuera de la tabla de casos borde en [authorization/SPEC.md](../brain/identity-provider/authorization/SPEC.md); e incorporar visión C4 (Contexto y Contenedores) en [README.md](../../README.md). *(Actualización 2026-12-07)*: el sub-ítem sobre cambiar `SeaORM` a SQL nativo en `docs/brain/identity-provider/README.md` quedó **resuelto en sentido inverso por [ADR-003](../adr/ADR-003-use-seaorm-in-rust-backend-services.md)** (ratificando `SeaORM` en `infrastructure` como estándar para todos los backends Rust; el README del IdP ya fue sincronizado).
- [ ] **P1.3 — Creación de `docs/adr/`**: extraer de `odd/tasks/` las decisiones transversales clave (arquitectura hexagonal, estrategia SQL sin ORM, aislamiento por esquema PostgreSQL, comunicación interna por `EventBus` + ACL, política TLS-only y manejo de secretos). *(Actualización 2026-12-07)*: `docs/adr/` ya fue creado y aceptado el `2026-12-07` con [ADR-001](../adr/ADR-001-use-rust-for-backend-services.md), [ADR-002](../adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) y [ADR-003](../adr/ADR-003-use-seaorm-in-rust-backend-services.md) (descartando *"estrategia SQL sin ORM"* a favor de `SeaORM`), quedando pendientes únicamente eventuales ADRs adicionales sobre transporte TLS y custodia de secretos.
- [ ] **P1.4 — Endurecimiento operativo base**: habilitar soporte TLS hacia PostgreSQL, instrumentación con `tracing` (preservando redacción de secretos), rutas `/healthz` y `/readyz`, y *graceful shutdown* ante señales `SIGTERM`/`SIGINT`.
- [ ] **P1.5 — Orden recomendado de implementación de Bounded Contexts en `identity-provider`**: ejecutar la construcción siguiendo estrictamente las dependencias de dominio para minimizar retrabajo y *stubs* artificiales:
  1. `key-management` (base criptográfica, custodia de llaves, JWKS público y documento de descubrimiento OIDC).
  2. `identity-and-accounts` (ciclo de vida de cuentas, credenciales primarias/MFA y perfil del *resource owner*).
  3. `authentication` (sesiones autenticadas, evaluación de factores, bloqueos y cierre de sesión).
  4. `consent-and-grants` (otorgamiento, persistencia y revocación de consentimientos y alcances por usuario/cliente).
  5. `authorization` (orquestador final de `/authorize`, `/token`, PKCE, emisión de tokens firmados vía ACL con `key-management` y validación de clientes/cuentas/consentimientos).

### Prioridad `P2` — Madurez continua, contratos formales y mantenibilidad

- [ ] **P2.1 — Contratos formales y seguridad proactiva**: publicar especificaciones OpenAPI 3.1 por superficie HTTP, catálogo AsyncAPI para eventos del `EventBus`, Modelo de Amenazas STRIDE del Identity Provider y *runbooks* de respuesta a incidentes (compromiso de clave firmante, revocación masiva).
- [ ] **P2.2 — Patrón *Transactional Outbox***: incorporar tabla *outbox* por esquema de contexto cuando se activen reacciones asíncronas entre contextos que exijan entrega *at-least-once* garantizada (por ejemplo, cierre de sesiones y revocación de *grants* tras desactivación de cuenta o cliente).
- [ ] **P2.3 — Escalabilidad de consultas y limpieza de datos operativos**: añadir paginación basada en cursor en consultas administrativas y proceso programado de retención/purga sobre `registration_attempts`.
- [ ] **P2.4 — Higiene interna de módulos**: trasladar las anotaciones de serialización `serde` de RFC 7591 desde `application/dto` hacia `interface/http`, y modularizar `metadata.rs` y `aggregate.rs` en submódulos cohesivos de menor tamaño.
