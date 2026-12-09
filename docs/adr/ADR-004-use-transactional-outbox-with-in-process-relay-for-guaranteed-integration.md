# ADR-004: Adoptar Transactional Outbox por contexto con relay en proceso para la integración entre contextos con entrega garantizada

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-09 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | `identity-provider` (`client-registry`, `key-management`, `identity-and-accounts`, `authentication`, `consent-and-grants`, `authorization`, `audit-and-security`), [SPEC de audit-and-security](../brain/identity-provider/audit-and-security/SPEC.md) (BR-002, FR-001, FR-002, FR-067), [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [AUDIT-001](../audit/AUDIT-001-arquitectura-inicial.md) (P1.3, P2.2) |

## Contexto

Los *Bounded Contexts* del ecosistema Yimall se integran de forma asíncrona publicando Eventos de Dominio en el `EventBus`: la capa de aplicación extrae los eventos del agregado (`pull_events`), persiste la auditoría local en la misma transacción y publica los eventos tras confirmarla, o mediante *Transactional Outbox* cuando la reacción entre contextos requiere entrega garantizada (`CLAUDE.md`). Hasta ahora no existe un ADR que decida cómo se materializa esa entrega garantizada: la interventoría [AUDIT-001](../audit/AUDIT-001-arquitectura-inicial.md) lo registra como pendiente en P1.3 (ADR de comunicación interna por `EventBus` + ACL) y en P2.2 (tabla *outbox* por esquema de contexto cuando una reacción exija entrega *at-least-once*).

La necesidad se vuelve concreta con el [SPEC de audit-and-security](../brain/identity-provider/audit-and-security/SPEC.md) v0.2.0: los eventos de seguridad de los seis contextos de origen del `identity-provider` deben llegar a la copia central con entrega garantizada al menos una vez (BR-002 de ese SPEC), y los avisos del ciclo de vida de los clientes de `client-registry` llegan por el mismo canal (FR-067 de ese SPEC).

El estado actual no ofrece esa garantía: `client-registry` publica sus eventos después de confirmar la transacción mediante un `NoopEventPublisher` que descarta los errores (`apps/identity-provider/src/app.rs`). Si el proceso termina después de confirmar la transacción y antes de publicar, el evento se pierde sin rastro.

Además, [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md) aísla cada contexto en su propio esquema `<app>_<contexto>` y prohíbe `FOREIGN KEY`, vistas compartidas y `JOIN` entre esquemas, de modo que un contexto no puede leer ni escribir el estado de otro para entregarle un evento.

Esta decisión se limita a las reacciones entre contextos que requieren entrega garantizada. Los avisos síncronos entre contextos con reintentos (a 1 segundo, duplicando el intervalo hasta 5 minutos) que ya definen los SPEC de los contextos se mantienen como están.

### Impulsores de la decisión

- **Entrega garantizada**: ningún evento de seguridad se pierde si el proceso termina después de confirmar la transacción; la garantía es de entrega al menos una vez.
- **Desacoplamiento**: el contexto que publica no espera a sus suscriptores ni los conoce.
- **Escalado futuro**: poder separar los contextos en servicios independientes más adelante sin reescribir la integración.

## Opciones consideradas

### Opción 1: Tabla *outbox* en el esquema propio de cada contexto y relay en proceso

Cada contexto guarda sus eventos en una tabla *outbox* de su propio esquema, en la misma transacción local que el cambio del agregado y la auditoría local. Un relay que se ejecuta dentro del mismo binario lee el *outbox* y entrega los eventos a los suscriptores que corren en el mismo proceso.

- Ventajas: cumple la entrega garantizada, porque el evento queda confirmado junto con el cambio y el relay lo vuelve a intentar tras un reinicio; cumple el desacoplamiento, porque el contexto solo escribe en su *outbox*; respeta el aislamiento por esquema de ADR-002; no añade componentes de infraestructura nuevos.
- Desventajas: la entrega se limita a suscriptores dentro del mismo binario; al separar los contextos en servicios, el relay en proceso deberá sustituirse por una publicación hacia fuera del proceso (Opción 2); la entrega al menos una vez obliga a que cada suscriptor descarte duplicados.
- Resultado: elegida.

### Opción 2: Tabla *outbox* por contexto y relay que publica en un broker externo (NATS, Kafka o RabbitMQ)

Cada contexto guarda sus eventos en una tabla *outbox* de su propio esquema, igual que en la Opción 1, y un relay los publica en un broker de mensajería externo del que los suscriptores los consumen.

- Ventajas: cumple la entrega garantizada y el desacoplamiento; los suscriptores pueden estar en procesos o servicios distintos, lo que atiende directamente el escalado futuro.
- Desventajas: añade un componente de infraestructura externo (el broker) que hay que elegir, desplegar y operar, aunque hoy todos los contextos corren en el mismo binario; la entrega al menos una vez también obliga a que cada suscriptor descarte duplicados.
- Resultado: descartada por ahora; queda registrada como ruta de evolución para cuando los contextos se separen en servicios. Como la tabla *outbox* por contexto es común a ambas opciones, la evolución sustituye el relay sin cambiar cómo cada contexto registra sus eventos.

### Opción 3: Status quo: publicar después de confirmar la transacción con `NoopEventPublisher`

Es lo que hace hoy `client-registry`: publica los eventos después de confirmar la transacción mediante un `NoopEventPublisher` que descarta los errores (`apps/identity-provider/src/app.rs`).

- Ventajas: no requiere cambios.
- Desventajas: si el proceso termina después de confirmar la transacción y antes de publicar, el evento se pierde sin rastro.
- Resultado: descartada porque no cumple el impulsor «entrega garantizada».

## Decisión

Adoptaremos el patrón *Transactional Outbox* con una tabla *outbox* en el esquema propio de cada *Bounded Context* y un relay en proceso, dentro del mismo binario, que entrega los eventos a los suscriptores en proceso (Opción 1), para toda reacción entre contextos del ecosistema Yimall que requiera entrega garantizada.

- El contexto que publica inserta el evento en su *outbox* en la misma transacción local que el cambio del agregado y la auditoría local (flujo `pull_events` de `CLAUDE.md`).
- La entrega es al menos una vez: cada suscriptor descarta los duplicados por el identificador del evento (idempotencia).
- Los eventos de un mismo agregado se entregan en el orden en que se confirmaron.
- Una fila del *outbox* se elimina cuando todos sus suscriptores han confirmado su recepción.
- Reintentos: cuando un suscriptor falla o no confirma, el relay reintenta con la misma política de los avisos síncronos de los SPEC (primer reintento a 1 segundo, duplicando el intervalo hasta un máximo de 5 minutos), sin límite de intentos para los errores transitorios.
- Evento envenenado: el suscriptor distingue un error transitorio de uno permanente. Un error permanente declara el evento no procesable por ese suscriptor y el relay lo aparta a una tabla de eventos fallidos y continúa con los eventos posteriores del mismo agregado, de modo que un evento envenenado no los bloquea. El orden por agregado se garantiza entre los eventos entregados, no para un evento apartado.
- Suscriptores: se registran de forma estática en código, al arranque del binario, por tipo de evento. Una fila pendiente se entrega a los suscriptores vigentes en el momento de la entrega; un suscriptor nuevo recibe también las filas aún pendientes y uno retirado deja de ser requerido para eliminarlas.
- Confirmación e idempotencia: la confirmación de cada suscriptor se registra en el esquema del contexto que publica y los identificadores de eventos ya procesados se registran en el esquema del contexto suscriptor, sin cruzar esquemas (ADR-002).
- Versionado: cada evento lleva un campo de versión; dentro de una versión solo se permiten cambios aditivos y un cambio incompatible crea una versión nueva, que los suscriptores deben soportar.
- Los avisos síncronos entre contextos con reintentos ya definidos en los SPEC no cambian.
- La publicación en un broker externo (Opción 2) queda como ruta de evolución, no adoptada en esta decisión.

## Consecuencias

### Positivas

- Un evento confirmado junto con su cambio no se pierde aunque el proceso termine antes de entregarlo: el relay lo entrega después.
- El contexto que publica no depende de la disponibilidad ni del número de sus suscriptores.
- El aislamiento por esquema de ADR-002 se mantiene: cada contexto escribe solo en su propio *outbox*.
- La tabla *outbox* por contexto es la misma en la ruta de evolución hacia un broker externo.

### Negativas / compromisos

- Todos los suscriptores deben ser idempotentes, porque un evento puede llegar más de una vez.
- La entrega queda limitada a suscriptores del mismo binario hasta adoptar la ruta de evolución.
- Cada contexto que publica con entrega garantizada añade una tabla *outbox* a su esquema y su transacción local incluye la escritura en ella.

### Riesgos

- Un suscriptor que nunca confirma impide eliminar las filas del *outbox* → los errores permanentes se apartan a la tabla de eventos fallidos y no bloquean los eventos posteriores del agregado; un error transitorio sostenido se reintenta sin límite → sin mitigación decidida (sin mecanismo de alerta definido).
- Un evento apartado rompe el orden por agregado para ese evento → aceptado como compromiso de esta decisión.
- Un suscriptor que no descarta duplicados procesa dos veces un mismo evento → sin mitigación decidida más allá de la regla de cumplimiento de idempotencia.

## Cumplimiento

- La tabla *outbox* de un contexto reside en el esquema propio de ese contexto (`<app>_<contexto>`); no se crea en `public` ni en el esquema de otro contexto.
- La inserción en el *outbox* ocurre en la misma transacción local que el cambio del agregado y la auditoría local.
- Cada suscriptor descarta los eventos duplicados por el identificador del evento.
- Los eventos de un mismo agregado se entregan en el orden en que se confirmaron, salvo un evento apartado por error permanente.
- Un evento que un suscriptor declara no procesable se aparta a la tabla de eventos fallidos y no bloquea los eventos posteriores del agregado.
- Los suscriptores se registran de forma estática en código, por tipo de evento.
- Cada evento lleva un campo de versión y dentro de una versión solo se permiten cambios aditivos.
- Ninguna tabla *outbox* declara `FOREIGN KEY`, vistas compartidas o consultas `JOIN` con otro esquema.
- Una fila del *outbox* se elimina solo cuando todos sus suscriptores han confirmado la recepción.
- La verificación del cumplimiento es la revisión humana obligatoria de cambios y PRs antes de su aprobación.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.4 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

- Ninguno registrado.

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-07 | Propuesta inicial |
| 0.2 | 2026-12-08 | Añadido el status quo (publicar después de confirmar con `NoopEventPublisher`) como Opción 3, descartada por no cumplir la entrega garantizada (Usuario, 2026-12-08) |
| 0.3 | 2026-12-09 | Respondidas las seis preguntas abiertas: política de reintentos, evento envenenado, registro de suscriptores, ubicación de la confirmación e idempotencia, versionado del contrato y verificación del cumplimiento (Usuario, 2026-12-09) |
| 0.4 | 2026-12-09 | Aceptación |
