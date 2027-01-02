# IDW-ADR-001: Construir la interfaz de identidad con React y Vite como archivos estáticos

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-001](../ADR-001-use-rust-for-backend-services.md), [ADR-006](../ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md), [WEB-ADR-001](../web/WEB-ADR-001-use-nextjs-app-router.md), [SPEC de identity-web](../../brain/identity-web/SPEC.md) |

## Contexto

[ADR-006](../ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) separa la interfaz de identidad del motor. Hay que elegir cómo se construye. El portal `web` usa Next.js ([WEB-ADR-001](../web/WEB-ADR-001-use-nextjs-app-router.md)) por motivos que aquí no aplican: posicionamiento en buscadores, HTML inicial completo y prerenderizado de contenido. Las pantallas de identidad no se indexan y dependen de cada solicitud.

### Impulsores de la decisión

- Son las páginas que reciben contraseñas: deben tener pocas piezas y una `Content-Security-Policy` sin scripts en línea.
- No añadir un servidor en el camino del inicio de sesión.
- Aprovechar lo que el equipo ya usa en `apps/web`.

## Opciones consideradas

### Opción 1: mantener las pantallas en Rust (situación actual)

- Resultado: descartada por [ADR-006](../ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md).

### Opción 2: Next.js con servidor

- Ventajas: un solo framework en el monorepo; rutas dinámicas nativas.
- Desventajas: un proceso Node.js que operar y parchear, sin el cual no hay inicio de sesión; una CSP estricta exige nonces, que [obligan a renderizar cada página por solicitud](https://nextjs.org/docs/app/guides/content-security-policy); el servidor recibiría las cookies de sesión del motor al compartir origen.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 3: Next.js exportado como archivos estáticos

- Ventajas: sin servidor.
- Desventajas: [no admite](https://nextjs.org/docs/app/guides/static-exports) rutas dinámicas con identificadores desconocidos al compilar, como `/signin/requests/{id}`; sin nonces, la CSP estricta depende de una función experimental.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 4: React con Vite, como archivos estáticos

- Ventajas: solo archivos en producción; CSP con `script-src 'self'` sin nonces; comparte React, TypeScript y las librerías de interfaz con `apps/web`.
- Desventajas: dos herramientas de construcción en el monorepo; las rutas y el código compartido con `apps/web` se resuelven aparte.
- Resultado: elegida (Usuario, 2027-01-01).

## Decisión

Construiremos `identity-web` en `apps/identity-web` con **React, TypeScript y Vite**, en sus últimas versiones estables. Se publica como **archivos estáticos** que sirve el proxy de ADR-006, sin servidor propio. Toda la lógica de identidad permanece en el `identity-provider` (ADR-001).

## Consecuencias

### Positivas

- Nada que ejecutar en producción para la interfaz.
- La CSP se fija con cabeceras iguales para todos los usuarios.

### Negativas / compromisos

- Sin JavaScript no hay pantallas; se muestra un aviso.
- El equipo mantiene Next.js en el portal y Vite aquí.

### Riesgos

- Una dependencia comprometida podría leer contraseñas → **Mitigación**: pocas dependencias, versiones exactas en el archivo de bloqueo, ningún script de terceros y una CSP que solo permite conectar con el propio origen ([IDW-ADR-002](IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md)).
- La interfaz puede terminar acumulando reglas de negocio → **Mitigación**: BR-001 de la SPEC y las reglas de *Cumplimiento*.

## Cumplimiento

- La construcción produce solo archivos estáticos; no hay código de servidor en `apps/identity-web`.
- El HTML publicado no contiene scripts en línea.
- La versión de cada dependencia queda fijada en el archivo de bloqueo.
- Se verifica mediante revisión humana de cambios y las pruebas de US-015.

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

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | Aceptación por `briancastro-bc` |
