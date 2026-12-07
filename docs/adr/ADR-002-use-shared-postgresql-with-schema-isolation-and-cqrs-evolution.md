# ADR-002: Adoptar una base de datos PostgreSQL general aislada por esquemas de contexto con evolución a CQRS

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-07 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | `identity-provider` (`client-registry`, `key-management`, `identity-and-accounts`, `authentication`, `consent-and-grants`, `authorization`), `resource-server`, `trucker`, [AUDIT-001](../audit/AUDIT-001-arquitectura-inicial.md), [ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md) |

## Contexto

El ecosistema Yimall integra un `identity-provider` —que actúa exclusivamente como servidor OAuth 2.0 y OpenID Connect propietario de sus tablas y referencias internas— junto con proyectos de negocio correlacionados (`resource-server`, `trucker`, marketplace). Para el MVP se requiere operar sobre una base de datos PostgreSQL general que reduzca la complejidad y el costo de infraestructura, pero `AUDIT-001` (`R-02`, `R-03`) evidenció que compartir el esquema `public` provoca colisiones entre tablas homónimas (`audit_events`, control de migraciones) y que bloquear filas en lecturas degrada la concurrencia. Asimismo, la arquitectura debe permitir escalar progresivamente hacia una separación Command-Query (CQRS) sin reescribir la lógica de dominio.

### Impulsores de la decisión

- Bajo costo y simplicidad operativa en el MVP al administrar un único motor PostgreSQL LTS general para los proyectos correlacionados.
- Aislamiento estricto por *Bounded Context* (DDD Hexagonal) que preserve al IdP estrictamente como servidor OAuth 2.0 / OIDC desacoplado a nivel SQL de los proyectos de negocio y permita extraer bases o evolucionar a CQRS sin reescribir el dominio.
- Rendimiento concurrente predecible evitando contención entre escrituras transaccionales y consultas de lectura.

## Opciones consideradas

### Opción 1: Esquema `public` compartido en una única base de datos PostgreSQL (status quo en `client-registry`)

- Ventajas: configuración inicial mínima sin gestión de esquemas.
- Desventajas: colisión inmediata de tablas de auditoría y migraciones al incorporar nuevos contextos, ausencia de fronteras de permisos SQL y alto riesgo de acoplamiento accidental entre proyectos.
- Resultado: descartada porque rompe la autonomía de cada *Bounded Context* y compromete el aislamiento de seguridad del IdP.

### Opción 2: Una instancia PostgreSQL con bases de datos lógicas separadas por aplicación y esquemas por contexto

- Ventajas: separación de catálogo a nivel de base lógica por aplicación desde el inicio.
- Desventajas: requiere aprovisionar, respaldar y gestionar múltiples bases lógicas separadas cuando el MVP busca operar sobre una única base de datos general.
- Resultado: descartada para la etapa MVP porque se prioriza una base de datos lógica general unificada gobernada por esquemas y roles estrictos.

### Opción 3: Instancias PostgreSQL físicamente independientes por aplicación desde el MVP

- Ventajas: aislamiento total de cómputo, almacenamiento y red desde el primer día.
- Desventajas: multiplica costos fijos y sobrecarga operativa de administración, monitoreo y respaldos antes de validar tracción productiva.
- Resultado: descartada porque contradice la restricción de simplicidad y eficiencia operativa del MVP.

### Opción 4: Una instancia y una base de datos lógica PostgreSQL general en el MVP, aislada por esquemas dedicados por Bounded Context (`<app>_<contexto>`) con ruta de evolución a CQRS

- Ventajas: mantiene un único motor y base general en el MVP, elimina colisiones de nombres y permisos entre el IdP y los proyectos correlacionados, impide acoplamiento físico entre contextos y habilita escalar lecturas y escrituras por fases sin alterar el dominio.
- Desventajas: exige disciplina estricta de permisos SQL por esquema y renunciar a claves foráneas físicas entre contextos distintos.
- Resultado: elegida.

## Decisión

Adoptaremos en el MVP una única instancia y base de datos lógica **PostgreSQL LTS** general para los proyectos del ecosistema, aislando cada *Bounded Context* en su propio esquema con convención `<app>_<contexto>` (por ejemplo `idp_client_registry`, `idp_key_management`, `trucker_<contexto>`), con su propio historial de migraciones y rol SQL dedicado.

El `identity-provider` mantendrá encapsuladas sus tablas dentro de sus esquemas `idp_*`: ningún proyecto correlacionado ni contexto vecino podrá definir `FOREIGN KEY` ni ejecutar `JOIN` entre esquemas distintos, correlacionándose únicamente mediante identificadores estándar OAuth 2.0 / OIDC (`sub`, `client_id`), puertos ACL o eventos de dominio en el `EventBus`. Sobre esta base aplicaremos **CQRS-lite** desde el MVP (separando en código escrituras transaccionales de consultas proyectadas a DTOs sin bloqueos `FOR UPDATE`), habilitando una evolución escalonada hacia réplicas de lectura y proyecciones CQRS asíncronas (*Transactional Outbox*) o extracción física de esquemas cuando la demanda lo justifique.

## Consecuencias

### Positivas

- Operación simple de una sola base PostgreSQL en el MVP sin sacrificar fronteras DDD ni la seguridad del servidor OAuth 2.0 / OIDC.
- Preparación directa para enrutar lecturas y escrituras por separado o extraer un proyecto a su propio servidor sin reescribir consultas ni lógica de dominio.

### Negativas / compromisos

- Ausencia de integridad referencial por `FOREIGN KEY` entre contextos y entre el IdP y los servidores de recursos, por lo que la consistencia entre proyectos debe resolverse mediante tokens OIDC, ACLs o eventos.
- En el MVP todos los esquemas comparten los recursos de cómputo y conexiones de la misma instancia primaria.

### Riesgos

- Acceso cruzado indebido entre esquemas o agotamiento de conexiones al escalar múltiples servicios sobre la misma base general → **Mitigación**: configuración de roles PostgreSQL con privilegios mínimos y `search_path` restringido al esquema propio de cada contexto, junto con la adopción de PgBouncer y réplicas de lectura cuando escale la concurrencia.

## Cumplimiento

- Ningún *Bounded Context* puede crear tablas de negocio ni tablas de control de migraciones en el esquema `public`; debe operar exclusivamente sobre su esquema `<app>_<contexto>`.
- Está prohibido declarar `FOREIGN KEY`, vistas compartidas o consultas `JOIN` que crucen dos esquemas distintos.
- Las operaciones de solo lectura y verificación sin mutación deben ejecutarse por puertos de consulta sin adquirir bloqueos `SELECT ... FOR UPDATE`.
- El cumplimiento se verifica mediante revisión humana obligatoria de cambios y PRs antes de su aprobación.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

- Ninguno registrado.

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-07 | Propuesta inicial |
| 0.2 | 2026-12-07 | Aceptación |
