# Yimall

> **Fuente única de verdad**: `AGENTS.md` contiene todas las reglas, convenciones y lineamientos arquitectónicos del repositorio, válidos para cualquier agente de IA (Codex, Gemini/Antigravity, Cursor, OpenCode, Copilot, Claude, etc.). `CLAUDE.md` lo importa y solo añade reglas exclusivas de Claude Code; ninguna regla común se duplica allí.

## Estructura del repositorio y documentación como punto inicial

| Ruta | Propósito |
| --- | --- |
| `docs/brain/<app>/<contexto>/` | Especificaciones normativas (*Spec-First*): requisitos EARS, reglas de negocio e historias de usuario en Gherkin. |
| `docs/brand/` | Identidad visual, activos de marca y lineamientos gráficos corporativos. |
| `docs/marketing/` | Estrategia de contenido y lineamientos para redes sociales, subordinados a `docs/brand/`. |
| `docs/assets/<app>/` | Recursos de apoyo de cada aplicación que no son especificación ni código (mockups, diagramas, capturas), agrupados por tipo: p. ej. `docs/assets/web/mockups/`. Los activos de marca van en `docs/brand/`. |
| `docs/adr/` | Registros de Decisiones de Arquitectura (ADR) globales (`ADR-NNN`) e índice de la jerarquía. |
| `docs/adr/<app>/` | ADR propias de cada aplicación (`<PREFIJO>-ADR-NNN`, p. ej. `IDP-ADR-001`), con su propio índice `README.md`. |
| `docs/audit/` | Índice histórico e informes de trazabilidad de interventorías de arquitectura e ingeniería. |
| `odd/tasks/` | Seguimiento operativo de tareas e implementación bajo *Organic Driven Development* (ODD). |
| `apps/<app>/` | Código fuente, migraciones, pruebas y configuración específica de cada aplicación. |

- **Regla de oro documental**: tanto las especificaciones en `docs/brain/` como el registro de decisiones en `docs/adr/README.md` son lectura inicial obligatoria antes de diseñar o escribir código, junto con `docs/adr/<app>/README.md` de la aplicación afectada. Ningún cambio funcional o estructural se implementa sin contrastar primero su especificación y los ADRs vigentes.
- **Flujo de construcción obligatorio**: **Spec-First & ADR → ODD → TDD** (especificaciones normativas en `docs/brain/` y decisiones arquitectónicas en `docs/adr/`, trazabilidad operativa en `odd/tasks/` y verificación guiada por pruebas y contratos).

## Gobernanza de Decisiones de Arquitectura (ADR)

- **Consulta previa obligatoria**: antes de diseñar arquitectura, introducir dependencias o frameworks, alterar esquemas de persistencia o modificar límites entre contextos o aplicaciones, todo agente debe revisar `docs/adr/README.md`, el índice `docs/adr/<app>/README.md` de la aplicación afectada y los ADRs aplicables.
- **Revisión de ADRs obligatoria, sin excepciones**: ninguna tarea de diseño, implementación, refactorización, delegación o revisión empieza sin haber **leído completos** los ADRs aplicables (no basta con el índice ni con lo que recuerde el agente). Además:
	- El plan o documento ODD enumera los ADRs aplicables y cómo se cumple cada uno.
	- Todo *prompt* delegado a un subagente incluye las rutas de esos ADRs y exige leerlos antes de escribir.
	- Antes de dar una tarea por cerrada se contrasta el resultado con la sección *Cumplimiento* de cada ADR **y con la intención de su decisión** (contexto y opciones descartadas), no solo con su letra.
	- Copiar el patrón de código existente no sustituye la revisión: si el código ya diverge de un ADR, se advierte al usuario **antes** de replicarlo.
	- Ante una desviación o una duda de interpretación, detenerse y preguntar.
- **Jerarquía de ADRs (global → aplicación)**: las ADR globales (`docs/adr/`, `ADR-NNN`) rigen todo el ecosistema y toda aplicación las hereda. Las ADR de aplicación (`docs/adr/<app>/`, `<PREFIJO>-ADR-NNN`) solo rigen su aplicación y, cuando están `Aceptadas`, prevalecen dentro de ella sobre la ADR global que declaren en su campo `Prevalece sobre`; la ADR global sigue vigente para el resto del ecosistema. Una decisión que deba valer para todo el ecosistema se registra como ADR global, nunca en la carpeta de una aplicación. Las reglas completas están en la sección *Jerarquía* de `docs/adr/README.md`.
- **Respeto estricto al ciclo de vida (`Propuesto`, `Aceptado`, `Rechazado`, `Sustituido por ADR-xxx`)**:
	- Los ADRs en estado `Aceptado` son **inmutables y vinculantes**; sus reglas de *Cumplimiento* son obligatorias en implementación y revisión.
	- Los ADRs en estado `Propuesto` reflejan decisiones arquitectónicas pendientes de revisión humana: los agentes deben considerarlos como lineamiento en evaluación, advertir cualquier contradicción antes de escribir código afectado y **nunca** cambiar su estado a `Aceptado` o `Rechazado` sin confirmación explícita del usuario.
- **Evolución mediante nuevos ADRs (`adr-definition`)**: cualquier nueva decisión arquitectónica significativa o cambio sobre un ADR aceptado debe registrarse creando un nuevo ADR en el nivel que corresponda (`docs/adr/` si es global, `docs/adr/<app>/` si es de una aplicación), sustituyendo al anterior del mismo nivel cuando aplique y manteniendo sincronizado el `README.md` de ese nivel.

## Arquitectura de software (DDD + Arquitectura Hexagonal)

Las aplicaciones de dominio complejo se estructuran mediante **Domain-Driven Design (DDD)** táctico y **Arquitectura Hexagonal (Ports & Adapters)**, respetando una dirección de dependencias estrictamente hacia adentro:

`shared_kernel` ← `domain` ← `application` ← `infrastructure` / `interface`

| Capa | Reglas obligatorias |
| --- | --- |
| `shared_kernel` | Solo tipos y utilidades transversales libres de reglas de un contexto específico (reloj/marcas de tiempo, envoltorios de secretos, primitivas de comparación segura, categorías base de error y contratos del `EventBus`). |
| `domain` | Libre de frameworks, transporte HTTP, serialización externa, base de datos o E/S. Invariantes protegidas en **Agregados** y ***Value Objects*** inmutables (sin primitivas desnudas para conceptos del dominio ni *setters* públicos). |
| `application` | Orquesta casos de uso y límites transaccionales (`UnitOfWork`). Separa escrituras y lecturas (**CQRS-lite**). |
| `infrastructure` | Implementa puertos secundarios (persistencia, criptografía, clientes de red, mensajería) sin filtrar detalles técnicos al dominio. En servicios backend en Rust, la persistencia PostgreSQL emplea `SeaORM` (`sea-orm` + `sea-orm-migration`) confinado exclusivamente a `infrastructure`; las tablas se acceden mediante **entidades SeaORM** en `infrastructure/postgres/entity/`, y el SQL escrito a mano queda reservado a lo que el ORM no exprese, con la justificación en un comentario ([ADR-005](docs/adr/ADR-005-access-postgresql-tables-through-seaorm-entities.md)) (prohibido importar `sea_orm` en `shared_kernel`, `domain` o `application`, [ADR-003](docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md)), y el código de producción prohíbe `unsafe` y exige `rustfmt` y `clippy` sin advertencias ([ADR-001](docs/adr/ADR-001-use-rust-for-backend-services.md)). |
| `interface` | Adaptadores primarios (HTTP, CLI, consumidores) encargados de validar formato de entrada y traducir errores del dominio al protocolo de salida. |

- **Creación frente a rehidratación**: separar explícitamente los constructores de negocio (`register` / `validate`, que exigen políticas vigentes y registran eventos de dominio) de la reconstrucción desde persistencia (`restore` / `from_primitives`, que valida invariantes estructurales sin invalidar registros históricos ante cambios de política).
- **CQRS-lite sin contención innecesaria**: los repositorios de escritura residen en `domain` y aplican bloqueo pesimista (`FOR UPDATE`) únicamente cuando el caso de uso muta estado; las lecturas y verificaciones sin mutación usan puertos de consulta y DTOs en `application` sin bloqueo de filas.
- **Errores y seguridad por diseño**: el dominio expone categorías canónicas en `DomainError`, traducidas al protocolo únicamente en un adaptador de borde (`interface`). Está prohibido exponer secretos en claro, hashes, tokens o trazas internas en logs, respuestas de error o implementaciones `Debug`/`Display` (usar siempre redacción explícita `<redacted>`).

## Comunicación entre Contextos Delimitados (`Bounded Contexts`) y `EventBus`

- **Autonomía estricta por contexto**: cada *Bounded Context* es dueño exclusivo de su lenguaje ubicuo, agregados, migraciones y modelo de persistencia. Conforme a [ADR-002](docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), en el MVP se opera sobre una instancia y base lógica PostgreSQL LTS general donde cada *Bounded Context* aísla sus tablas e historial de migraciones en su propio esquema bajo la convención **`<app>_<contexto>`** (p. ej. `idp_client_registry`, `idp_key_management`), con rol SQL dedicado y `search_path` restringido; está prohibido crear tablas de negocio o de migraciones en el esquema `public`, así como definir `FOREIGN KEY`, vistas compartidas o consultas `JOIN` entre esquemas distintos o invocar repositorios de otro contexto.
- **Integración asíncrona dirigida por eventos (`EventBus` + DDD)**: los contextos internos se comunican de forma desacoplada publicando **Eventos de Dominio** inmutables en el **`EventBus`**. Los agregados acumulan sus eventos durante la operación de negocio; la capa de aplicación los extrae (`pull_events`), persiste la traza de auditoría en la misma transacción local y publica los eventos en el `EventBus` tras confirmar la transacción (o mediante *Transactional Outbox* cuando la reacción entre contextos requiera entrega garantizada). Los contextos suscriptores reaccionan ejecutando sus propios casos de uso.
- **Integración síncrona puntual (ACL)**: cuando un flujo requiera consulta o validación inmediata de otro contexto, debe realizarse exclusivamente mediante identificadores tipados a través de un puerto **Anti-Corruption Layer (ACL)** definido en el contexto consumidor, traduciendo siempre la respuesta a tipos propios.

## Convenciones

### UI/UX

| Concepto | Uso |
| --- | --- |
| Stepper | ... |

## Stack

Todo servicio backend hereda el estándar transversal definido en las ADR globales de `docs/adr/` (cualquier excepción requiere una ADR de aplicación aceptada en `docs/adr/<app>/` que declare `Prevalece sobre`), mientras que `docs/brain/<app>/README.md` documenta las particularidades funcionales, frontends o detalles propios de cada aplicación.

| Componente | Valor | Versión / Regla | Referencia |
| --- | --- | --- | --- |
| Lenguaje backend | Rust (Cargo) | Estándar predominante (sin `unsafe` en producción; excepciones requieren ADR) | [ADR-001](docs/adr/ADR-001-use-rust-for-backend-services.md) |
| Base de datos | PostgreSQL | `lts` (instancia/base general aislada por esquemas `<app>_<contexto>` + evolución CQRS) | [ADR-002](docs/adr/ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) |
| ORM y migraciones (Rust) | SeaORM (`sea-orm` + `sea-orm-migration`) | Confinado exclusivamente a `infrastructure` | [ADR-003](docs/adr/ADR-003-use-seaorm-in-rust-backend-services.md) |

**lts:** última versión estable.

## Reglas no negociables

- No realizar commits. Todo cambio en el código requiere revisión y aprobación humana.
- El .gitignore global tiene prioridad. Cada aplicación en `apps/<app name>` tiene su propio .gitignore, pero este solo ignora lo específico de cada tecnología.
