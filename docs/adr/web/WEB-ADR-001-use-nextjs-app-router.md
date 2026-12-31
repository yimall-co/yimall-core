# WEB-ADR-001: Adoptar Next.js con App Router para el portal web

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-001](../ADR-001-use-rust-for-backend-services.md), [SPEC de landing](../../brain/web/landing/SPEC.md) |

## Contexto

Yimall necesita un portal público que sea el punto de partida de sus ventas. Debe responder rápido, ser legible para los buscadores y permitir una experiencia interactiva. El monorepo solo tiene servicios en Rust y ninguna decisión sobre frontend.

### Impulsores de la decisión

- Contenido completo en el HTML inicial, para buscadores y para una primera pinta rápida.
- Un solo framework para páginas, metadatos, imágenes, fuentes e idiomas.
- El usuario fijó React, Next.js en su versión más reciente y App Router.
- ADR-001 exige Rust en los servicios backend: hay que delimitar qué puede hacer el servidor de Next.js.

## Opciones consideradas

### Opción 1: sin framework web (situación actual)

- Ventajas: ninguna dependencia nueva.
- Desventajas: no hay portal ni forma común de construir interfaces públicas.
- Resultado: descartada porque no resuelve la necesidad.

### Opción 2: React como aplicación de página única, sin renderizado en servidor

- Ventajas: despliegue de archivos estáticos muy simple.
- Desventajas: el contenido depende de JavaScript, lo que retrasa la primera pinta y debilita el SEO.
- Resultado: descartada porque contradice la prioridad de posicionamiento.

### Opción 3: Next.js con App Router

- Ventajas: prerenderizado, *Server Components*, metadatos, imágenes y fuentes en un mismo framework.
- Desventajas: suma un segundo ecosistema (Node.js y TypeScript) al monorepo y versiones mayores frecuentes.
- Resultado: elegida.

## Decisión

Construiremos el portal en `apps/web` con **React** y **Next.js en su última versión estable, con App Router y TypeScript**. Al redactar esta ADR, la última versión publicada es `16.5.3`. `web` es una aplicación de presentación y no un servicio backend: su código de servidor se limita a renderizar, elegir la presentación y entregar el formulario de contacto. Cualquier lógica de negocio o persistencia pertenece a un servicio en Rust (ADR-001).

## Consecuencias

### Positivas

- HTML completo desde la primera respuesta.
- Metadatos, imágenes y fuentes con un mecanismo único.
- ADR-001 sigue vigente y con un límite claro.

### Negativas / compromisos

- El equipo mantiene dos cadenas de herramientas: Cargo y Node.js.
- Seguir la última versión exige actualizar con frecuencia.

### Riesgos

- Un cambio de versión mayor puede romper el portal → **Mitigación**: versión exacta en el archivo de bloqueo y actualización en un cambio propio.
- El servidor de Next.js puede terminar acumulando lógica de negocio → **Mitigación**: reglas de *Cumplimiento* de esta ADR.

## Cumplimiento

- El portal vive en `apps/web` y usa App Router; no existe la carpeta `pages/`.
- La versión de Next.js es la última estable al iniciar el proyecto y queda fijada en el archivo de bloqueo.
- Los componentes son *Server Components* salvo que necesiten interacción o APIs del navegador.
- `apps/web` no accede a PostgreSQL ni guarda datos.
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
| Elegir el gestor de paquetes de JavaScript del monorepo | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción. Queda confirmado que entregar el formulario no es un servicio backend según ADR-001 |
