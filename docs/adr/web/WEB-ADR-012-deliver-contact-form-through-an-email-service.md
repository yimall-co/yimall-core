# WEB-ADR-012: Entregar el formulario de contacto con un servicio de envío de correo

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-001](WEB-ADR-001-use-nextjs-app-router.md), [WEB-ADR-008](WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md), [WEB-ADR-009](WEB-ADR-009-ask-one-question-per-step-in-contact.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (FR-022 a FR-024, BR-009) |

## Contexto

El portal no guarda los contactos en una base de datos propia (BR-009). El correo a `hola@yimall.co` es la única copia, así que un envío que se pierde sin avisar es un cliente perdido. El portal se aloja en Vercel, que no incluye un servidor de correo.

### Impulsores de la decisión

- Saber si el correo fue aceptado antes de confirmarle a la persona.
- Tener registro de los rebotes y fallos de entrega.
- Poca operación.
- Protección de datos personales.

## Opciones consideradas

### Opción 1: SMTP del buzón actual

- Ventajas: no suma proveedores.
- Desventajas: suele tener límites de envío y da poca información cuando algo falla.
- Resultado: descartada por el usuario.

### Opción 2: guardar cada contacto en una base de datos y además avisar por correo

- Ventajas: ningún contacto se pierde.
- Desventajas: exige un servicio en Rust con PostgreSQL y obligaciones de conservación.
- Resultado: fuera del MVP: PROP-002 de la SPEC.

### Opción 3: servicio de envío de correo, con Resend como primera opción

- Ventajas: informa si acepta cada correo y si luego falla; se integra con Vercel.
- Desventajas: suma un proveedor que trata datos personales y tiene su propio costo.
- Resultado: elegida.

## Decisión

El servidor del portal entregará cada formulario a `hola@yimall.co` mediante un **servicio de envío de correo, con Resend como primera opción**. La confirmación aparece solo cuando el servicio acepta el correo. El código depende de una función propia de entrega y no del proveedor, para poder cambiarlo.

## Consecuencias

### Positivas

- La persona nunca ve una confirmación falsa.
- Cambiar de proveedor no afecta al formulario.

### Negativas / compromisos

- Otro proveedor que administrar y pagar.
- La política de datos debe nombrarlo como encargado del tratamiento.

### Riesgos

- El servicio acepta el correo, pero no llega al buzón → **Mitigación**: revisar los avisos de rebote del proveedor.
- El correo se marca como spam → **Mitigación**: verificar el dominio `yimall.co` con los registros que indique el proveedor.
- El proveedor deja de funcionar → **Mitigación**: el portal informa el fallo y ofrece WhatsApp y el correo oficial (FR-024).

## Cumplimiento

- La confirmación se muestra solo después de que el servicio acepta el correo.
- El correo de la persona va como dirección de respuesta, nunca como remitente.
- La clave del servicio se guarda como variable de entorno en Vercel.
- Los registros del portal no contienen datos del formulario.
- El proveedor aparece en la política de datos antes de publicar el formulario.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Confirmar los límites, el costo y la región de datos de Resend | `briancastro-bc` | abierto |
| Verificar el dominio `yimall.co` en el proveedor | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc` |
