# ADR-007: Alojar el motor de identidad, su interfaz y PostgreSQL en Render

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md), [ADR-004](ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md), [ADR-006](ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), [IDW-ADR-001](identity-web/IDW-ADR-001-use-react-with-vite-as-static-files.md) |

## Contexto

[ADR-006](ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) publica el `identity-provider` e `identity-web` en un mismo origen detrás de Caddy, y dejó abierto dónde se alojan. También hay que alojar la base PostgreSQL general de [ADR-002](ADR-002-use-shared-postgresql-with-schema-isolation-and-cqrs-evolution.md).

Es una ADR global porque afecta a dos aplicaciones y a la base que comparte el ecosistema.

### Impulsores de la decisión

- Presupuesto bajo.
- Poder escalar.
- El motor no puede ser alcanzable desde internet sin pasar por el proxy (ADR-006).

## Opciones consideradas

Precios consultados el 2027-01-01, sin impuestos.

### Opción 1: todo en Render

- Ventajas: red privada entre el proxy, el motor y la base; sin servidores que administrar; recuperación de la base a un punto en el tiempo; unos 20 USD al mes más el disco.
- Desventajas: dependencia de un proveedor; la conexión a la base se cifra, pero sin verificar la identidad del servidor.
- Resultado: elegida (Usuario, 2027-01-01).

### Opción 2: `identity-web` en Vercel, y el proxy y el motor en Render

- Ventajas: vistas previas de la interfaz por cada cambio.
- Desventajas: una pieza más en el inicio de sesión; un tercero entregaría el JavaScript de la página que recibe contraseñas; no evita pagar el proxy.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 3: un servidor virtual con Docker Compose

- Ventajas: la más barata, unos 10 EUR al mes; igual al entorno local.
- Desventajas: los parches, las copias y la recuperación quedan a cargo del equipo, con todo en una sola máquina.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 4: la base en un proveedor especializado (Neon, Supabase o PlanetScale)

- Ventajas: funciones propias de cada uno.
- Desventajas: la base sale de la red privada; el relay de [ADR-004](ADR-004-use-transactional-outbox-with-in-process-relay-for-guaranteed-integration.md) consulta cada segundo e impide aprovechar la suspensión por inactividad de Neon; el plan gratuito de Supabase no incluye copias.
- Resultado: descartada (Usuario, 2027-01-01).

## Decisión

Alojaremos en **Render**, en una misma región, el proxy Caddy con los archivos de `identity-web` en una sola imagen, el `identity-provider` como servicio privado y la base **Render Postgres**. La infraestructura se describe en `render.yaml`. El dominio de producción del emisor es **`idp.yimall.co`** (Usuario, 2027-01-01); cambiarlo después invalida los tokens y los clientes registrados.

El portal `web` sigue en Vercel ([WEB-ADR-008](web/WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md)).

## Consecuencias

### Positivas

- Se cumple ADR-006 sin excepciones: el motor solo existe en la red privada.
- Cada pieza crece por separado: primero la base, después las instancias del motor.

### Negativas / compromisos

- Publicar la interfaz exige publicar también la imagen del proxy.
- Los secretos y el certificado interno se cargan a mano.

### Riesgos

- Render no documenta la cabecera con la IP del cliente ni el rango de su red privada, y un error haría que todos compartan límites y bloqueos → **Mitigación**: comprobar en el primer despliegue, antes de abrir a usuarios, que se guarda la IP real.
- El límite de 100 conexiones de la base frena el crecimiento del motor → **Mitigación**: calcular el pool por contexto antes de agregar instancias.
- El certificado interno vence → **Mitigación**: el procedimiento de renovación está en el README del motor.

## Cumplimiento

- El `identity-provider` se despliega como servicio privado, y la base no admite conexiones externas salvo durante una tarea de operación.
- Ningún secreto está en `render.yaml` ni en el repositorio.
- El proxy, el motor y la base están en la misma región.
- Se verifica mediante revisión humana de cambios.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.3 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Confirmar el dominio de producción del emisor | `briancastro-bc` | cerrado |
| Comprobar la IP del cliente en el primer despliegue | `briancastro-bc` | abierto |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | `briancastro-bc` confirma el dominio `idp.yimall.co` |
| 0.3 | 2027-01-02 | Aceptación por `briancastro-bc` |
