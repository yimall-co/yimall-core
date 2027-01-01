# IDP-ADR-001: Guardar las fotos de perfil en un almacenamiento de objetos

| Campo | Valor |
| --- | --- |
| Estado | Propuesto |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-002](../ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [SPEC de identity-and-accounts](../../brain/identity-provider/identity-and-accounts/SPEC.md) (FR-017 a FR-019, FR-034, BR-010, OQ-017), [US-005](../../brain/identity-provider/identity-and-accounts/user-stories/US-005-profile-picture.md) |

## Contexto

La cuenta puede tener una foto de perfil JPEG, PNG o WebP de hasta 2 MiB, servida en una URL pública no adivinable que se entrega a los clientes en el claim `picture` (BR-010). El SPEC de `identity-and-accounts` no dice dónde se guarda. La foto es un dato personal: debe eliminarse con la cuenta (FR-034) y dejar de servirse al reemplazarla o quitarla (FR-019).

El ecosistema solo opera hoy una instancia PostgreSQL ([ADR-002](../ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md)) y no tiene definido ningún almacenamiento de objetos.

### Impulsores de la decisión

- No cargar la base de datos compartida, ni sus copias de seguridad, con archivos de hasta 2 MiB por cuenta.
- Poder servir las fotos públicas sin que cada descarga pase por la base.
- Eliminar la foto de verdad cuando se elimina la cuenta.

## Opciones consideradas

### Opción 1: No guardar fotos (situación actual)

- Ventajas: sin infraestructura ni datos personales adicionales.
- Desventajas: no cumple US-005; el claim `picture` no existe.
- Resultado: vigente en el MVP inicial, hasta que se acepte esta ADR y se elija el proveedor (Usuario, 2027-01-01).

### Opción 2: Guardarlas en PostgreSQL

- Ventajas: sin infraestructura nueva; la foto se elimina en la misma transacción que la cuenta.
- Desventajas: la base y sus copias crecen hasta 2 MiB por cuenta; cada descarga pública pasa por la base.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 3: Guardarlas en un almacenamiento de objetos

- Ventajas: escala por separado y alivia la base de datos.
- Desventajas: añade un proveedor y credenciales que operar; la eliminación ocurre fuera de la transacción de la cuenta y puede fallar por separado.
- Resultado: elegida, pendiente de definir el proveedor.

## Decisión

Guardaremos las fotos de perfil en un **almacenamiento de objetos**, accedido solo desde la capa `infrastructure` de `identity-and-accounts` por un puerto propio. Mientras esta ADR siga en `Propuesto` no se guardan fotos: el MVP inicial sale sin foto de perfil.

## Consecuencias

### Positivas

- La base de datos compartida no guarda archivos.
- El proveedor se puede cambiar sin tocar el dominio.

### Negativas / compromisos

- US-005 queda bloqueada hasta elegir el proveedor.
- El ecosistema suma un servicio que operar y pagar.

### Riesgos

- Una foto que sobrevive a su cuenta porque falló su eliminación → sin mitigación decidida (ver preguntas abiertas).

## Cumplimiento

- Ninguna foto de perfil se guarda en PostgreSQL.
- El cliente del almacenamiento de objetos solo se usa en `infrastructure`.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.1 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- ¿Qué proveedor de almacenamiento de objetos se usa, y en qué región? (`briancastro-bc`)
- ¿Cómo se garantiza la eliminación de la foto cuando se elimina la cuenta: avisos con reintentos como los de [ADR-004](../ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), u otro mecanismo? (`briancastro-bc`)
- ¿Se sirven las fotos desde el proveedor o a través del Identity Provider? BR-010 dice hoy «servida por el Identity Provider». (`briancastro-bc`)
- ¿Se eliminan los metadatos de la imagen, como la ubicación, antes de publicarla? (`briancastro-bc`)
- ¿La decisión debe valer para todo el ecosistema? En ese caso se registra como ADR global. (`briancastro-bc`)

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Elegir el proveedor y responder las preguntas abiertas | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
