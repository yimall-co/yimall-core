# WEB-ADR-008: Alojar el portal en Vercel con analítica sin cookies

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-001](WEB-ADR-001-use-nextjs-app-router.md), [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

El portal necesita una CDN, optimización de imágenes, ejecución de `proxy.ts` y una forma de medir visitas y contactos. El resto del ecosistema se prepara con Docker, pero el portal no comparte datos con esos servicios.

### Impulsores de la decisión

- Soporte directo de la última versión de Next.js.
- Medir sin cookies de seguimiento ni aviso de consentimiento.
- Poca operación para un sitio público.

## Opciones consideradas

### Opción 1: servidor propio con Docker

- Ventajas: coherente con el repositorio y sin proveedor externo.
- Desventajas: la CDN, la caché y las imágenes quedan a cargo del equipo.
- Resultado: descartada por su costo de operación.

### Opción 2: Cloudflare con adaptador

- Ventajas: CDN amplia y costo bajo.
- Desventajas: hay que validar cada función nueva de Next.js en el adaptador.
- Resultado: descartada por el riesgo de compatibilidad con la última versión.

### Opción 3: Vercel, con su analítica y Google Search Console

- Ventajas: soporte directo de Next.js y métricas reales de velocidad.
- Desventajas: dependencia del proveedor y plan de pago para uso comercial.
- Resultado: elegida.

## Decisión

Publicaremos el portal en **Vercel** con el dominio `yimall.co`. Mediremos con **Vercel Web Analytics y Speed Insights**, sin cookies, y con **Google Search Console**. No usaremos Google Analytics 4 en el MVP.

## Consecuencias

### Positivas

- Cada PR tiene una vista previa que se puede revisar.
- Métricas de velocidad de visitantes reales.
- Sin aviso de cookies.

### Negativas / compromisos

- Costo mensual del plan comercial.
- No se puede seguir a una misma persona entre visitas.

### Riesgos

- Dependencia del proveedor → **Mitigación**: no se usan almacenamiento ni APIs exclusivas de Vercel en el código de las páginas.
- Los eventos podrían incluir datos personales por error → **Mitigación**: lista cerrada de eventos en la SPEC.

## Cumplimiento

- Los eventos de analítica no contienen datos del formulario.
- El portal no instala cookies de seguimiento.
- Las vistas previas no se indexan.
- Los secretos se guardan como variables de entorno en Vercel, nunca en el repositorio.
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
| Definir el titular de la cuenta y del plan de Vercel | `briancastro-bc` | abierto |
| Confirmar el plan y el costo vigente | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
