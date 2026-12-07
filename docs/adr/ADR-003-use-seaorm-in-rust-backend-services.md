# ADR-003: Estandarizar SeaORM en la capa de infraestructura de los servicios backend en Rust

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-07 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | `identity-provider` (`client-registry`, `key-management`, `identity-and-accounts`, `authentication`, `consent-and-grants`, `authorization`), `resource-server`, `trucker`, [AUDIT-001](../audit/AUDIT-001-arquitectura-inicial.md), [ADR-001](ADR-001-use-rust-for-backend-services.md), [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) |

## Contexto

Habiendo definido Rust como lenguaje predominante de backend (`ADR-001`) y PostgreSQL LTS aislado por esquemas con separación CQRS-lite (`ADR-002`), es necesario unificar el marco de persistencia en Rust. La interventoría `AUDIT-001` detectó una contradicción activa: la especificación general del `identity-provider` declaraba **SeaORM**, mientras que `client-registry` se implementó sobre el driver síncrono `postgres` con `r2d2`, puentes `spawn_blocking` y un migrador SQL propio. Continuar sin estandarizar el acceso a datos obligaría a mantener adaptadores manuales heterogéneos o a convivir con pools síncronos y asíncronos dentro del mismo proceso.

### Impulsores de la decisión

- Productividad y estandarización en el acceso a datos asíncrono, proyecciones de consulta y gestión programática de migraciones en Rust mediante SeaORM.
- Rendimiento concurrente predecible y baja latencia integrándose de forma nativa con el runtime asíncrono (`tokio` / `axum`) sin ocupar hilos bloqueantes en espera de E/S de base de datos.
- Preservación estricta de DDD Hexagonal, manteniendo el dominio libre de detalles del ORM y facilitando el enrutamiento separado de comandos y consultas (`ADR-002`).

## Opciones consideradas

### Opción 1: SQL nativo síncrono con `postgres` + `r2d2` + `spawn_blocking` (status quo en `client-registry`)

- Ventajas: ya implementado en el primer contexto y permite traits síncronos simples.
- Desventajas: bloquea hilos del pool `spawn_blocking` de Tokio durante esperas de red o bloqueos SQL, exige codificación manual repetitiva de filas/migraciones y contradice la naturaleza asíncrona de los servidores HTTP en Rust.
- Resultado: descartada porque limita la escalabilidad concurrente y mantiene la divergencia frente al estándar documental del proyecto.

### Opción 2: SQL asíncrono sin ORM (`sqlx` directo)

- Ventajas: ejecución asíncrona pura y control directo sobre cada sentencia SQL.
- Desventajas: carece del modelo declarativo de entidades de infraestructura, composición tipada de consultas dinámicas y ergonomía de migraciones estructuradas en Rust que provee SeaORM sobre el mismo motor asíncrono.
- Resultado: descartada porque ofrece menor productividad y estandarización estructural al escalar múltiples contextos y aplicaciones en Rust.

### Opción 3: SeaORM asíncrono confinado estrictamente a la capa `infrastructure` en todos los servicios Rust

- Ventajas: integración asíncrona nativa con Tokio, sistema de migraciones programático (`sea-orm-migration`) configurable por esquema, soporte ergonómico tanto para transacciones de escritura (`ActiveModel`) como para proyecciones ligeras de lectura a DTOs (CQRS-lite), y alineación uniforme en todos los servicios Rust.
- Desventajas: añade dependencias de compilación, requiere mapeo explícito entre modelos de SeaORM y agregados de dominio, e implica refactorizar la persistencia actual de `client-registry`.
- Resultado: elegida.

## Decisión

Estandarizaremos **SeaORM** (junto con `sea-orm-migration`) como ORM y marco de persistencia PostgreSQL para **todas** las aplicaciones y servidores backend desarrollados en Rust, restringiendo su uso exclusivamente a la capa `infrastructure` para no contaminar `shared_kernel`, `domain` ni `application`.

Para evitar la coexistencia de dos pools de conexiones distintos (`r2d2` síncrono y `sea-orm` asíncrono) en el mismo binario, el contexto `client-registry` de `apps/identity-provider` deberá migrar su capa de persistencia y migraciones a SeaORM (bajo su esquema aislado conforme a `ADR-002`) **antes** de implementar el segundo *Bounded Context* del Identity Provider.

## Consecuencias

### Positivas

- Acceso a datos 100 % asíncrono y homogéneo en todos los backends Rust.
- Eliminación de la contradicción documental señalada en `AUDIT-001`.
- Gestión consistente de migraciones por esquema y facilidad para separar conexiones de escritura y lectura al evolucionar hacia CQRS.

### Negativas / compromisos

- Costo inmediato de migración de `client-registry` (adaptadores PostgreSQL, migraciones y firma asíncrona de puertos) antes de iniciar el segundo contexto del IdP.
- Sobrecarga de escribir traductores explícitos entre `Model` / `ActiveModel` y los Agregados del dominio.
- Incremento moderado en el tiempo de compilación por las macros de SeaORM.

### Riesgos

- Filtración de entidades o tipos de `sea_orm` hacia `domain` o `application` rompiendo la Arquitectura Hexagonal, e incremento en tiempos de compilación → **Mitigación**: control estricto en revisión humana obligatoria de cambios/PRs verificando que `domain` y `application` no importen `sea_orm`, acompañado de linters estrictos (`clippy`, `rustfmt`, prohibición de `unsafe`) y caché de compilación en BuildKit/CI.

## Cumplimiento

- Todo servicio o servidor backend en Rust que se conecte a PostgreSQL debe emplear `sea-orm` y `sea-orm-migration`, ubicando la tabla de migraciones dentro del esquema propio de cada contexto (`ADR-002`).
- Está prohibido importar o referenciar `sea_orm` dentro de los módulos `shared_kernel`, `domain` o `application`; toda entidad de SeaORM debe residir en `infrastructure` y traducirse explícitamente desde/hacia tipos del dominio o DTOs de aplicación.
- El contexto `client-registry` en `apps/identity-provider` debe completar su migración a SeaORM antes de integrar el segundo *Bounded Context* del servicio.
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
