# IDW-ADR-002: Componer una interfaz sobria con la marca y pocas dependencias

| Campo | Valor |
| --- | --- |
| Estado | Sustituido por IDW-ADR-003 |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | [IDW-ADR-003](IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md) |
| Relacionado | [IDW-ADR-001](IDW-ADR-001-use-react-with-vite-as-static-files.md), [WEB-ADR-005](../web/WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-016](../web/WEB-ADR-016-adopt-client-libraries-for-forms-data-and-motion.md), [WEB-ADR-018](../web/WEB-ADR-018-offer-light-and-dark-themes-and-a-scalable-language-picker.md) |

## Contexto

Las pantallas de identidad deben reconocerse como Yimall, cumplir WCAG 2.2 AA y cargar rápido. El portal ya tiene tokens de marca, componentes y un lenguaje visual interactivo con 3D, intro, sonido y animaciones.

### Impulsores de la decisión

- Reconocer la marca en el momento en que se pide una contraseña.
- Reducir el código que se ejecuta junto a las credenciales.
- Reutilizar componentes accesibles que el equipo ya conoce.

## Opciones consideradas

### Opción 1: conservar el estilo mínimo de las pantallas actuales

- Ventajas: casi sin dependencias.
- Desventajas: no comparte componentes ni temas con el portal.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 2: marca sobria, con tema claro y oscuro

- Ventajas: misma identidad que el portal, con poco peso.
- Desventajas: dos temas que diseñar y comprobar.
- Resultado: elegida (Usuario, 2027-01-01).

### Opción 3: el mismo lenguaje interactivo del portal

- Ventajas: experiencia idéntica a la landing.
- Desventajas: más peso y más dependencias en la página que recibe contraseñas.
- Resultado: descartada (Usuario, 2027-01-01).

## Decisión

Usaremos los **tokens de marca** de `docs/brand/DESIGN.md` y **shadcn/ui sobre Base UI con Tailwind CSS**, en tema claro y oscuro según la preferencia del sistema. Los formularios usan **react-hook-form y zod**, y las peticiones **TanStack Query**, como en el portal. Las rutas usan **React Router**. No se usan Three.js, intro, sonido ni React Bits, y las animaciones se limitan a transiciones CSS.

## Consecuencias

### Positivas

- Los componentes se copian al repositorio y se pueden auditar.
- La misma forma de construir formularios en las dos aplicaciones.

### Negativas / compromisos

- Los componentes comunes viven duplicados en `apps/web` y `apps/identity-web`. Se extraerán a un paquete compartido cuando haya duplicación real (Usuario, 2027-01-01).

### Riesgos

- Un componente puede inyectar estilos en línea que la CSP bloquee → **Mitigación**: comprobar cada componente con la CSP de producción antes de adoptarlo (US-015).

## Cumplimiento

- Ningún color, radio ni duración se escribe fuera de los tokens.
- Las dependencias de ejecución se limitan a las nombradas aquí y a React; añadir otra exige una ADR nueva.
- No se carga ningún recurso de terceros, incluidas las fuentes.
- Se verifica mediante revisión humana de cambios y las pruebas de US-014 y US-015.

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
| Responder las preguntas abiertas | `briancastro-bc` | cerrado |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | Respuestas del usuario: React Router y paquete compartido cuando haya duplicación real |
| 0.3 | 2027-01-01 | Aceptación por `briancastro-bc` |
