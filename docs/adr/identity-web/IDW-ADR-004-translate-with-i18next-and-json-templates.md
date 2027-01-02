# IDW-ADR-004: Traducir la interfaz con i18next y plantillas JSON

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [IDW-ADR-003](IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md), [WEB-ADR-015](../web/WEB-ADR-015-translate-with-better-i18n-and-remember-language.md), [PROP-001](../../brain/identity-web/proposals/PROP-001-additional-languages.md), [SPEC de identity-web](../../brain/identity-web/SPEC.md) (BR-005, NFR-002, NFR-004) |

## Contexto

Los textos de `identity-web` estaban escritos dentro de los componentes. Para sumar un idioma ([PROP-001](../../brain/identity-web/proposals/PROP-001-additional-languages.md)) había que reescribir cada pantalla.

El usuario pidió dejar la interfaz lista para traducir con `react-i18next` y sus plantillas JSON. IDW-ADR-003 exige una ADR para añadir una dependencia de ejecución. Las pantallas siguen solo en español (BR-005).

### Impulsores de la decisión

- Traducir sin tocar los componentes.
- Detectar en las pruebas un texto sin traducir.
- Cargar como máximo 150 KB de JavaScript comprimido en el inicio de sesión (NFR-004).
- No sumar orígenes ni servicios a las páginas que reciben contraseñas.

## Opciones consideradas

### Opción 1: mantener los textos en los componentes

- Ventajas: ninguna dependencia nueva.
- Desventajas: cada idioma obliga a reescribir las pantallas.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 2: `i18next` con `react-i18next` y plantillas JSON

- Ventajas: variables, plurales y formato del JSON definidos por la librería; claves comprobadas por TypeScript.
- Desventajas: dos dependencias de ejecución, más una indirecta, y unos 18 KB comprimidos en el inicio de sesión.
- Resultado: elegida (Usuario, 2027-01-01).

### Opción 3: `next-intl`, como en el portal

- Ventajas: la misma herramienta en las dos interfaces.
- Desventajas: está pensada para Next.js, e `identity-web` usa Vite (IDW-ADR-001).
- Resultado: no elegida.

## Decisión

Los textos de `identity-web` vivirán en **plantillas JSON de i18next**, en `src/locales/<idioma>/<espacio>.json`, y se mostrarán con **`react-i18next`**.

- El español es el idioma de origen y cubre cualquier texto que falte en otro.
- Las plantillas se publican **dentro del código**, sin pedirlas aparte. Las de «Mi cuenta» y del consentimiento viajan con sus pantallas.
- Las fechas y las horas se escriben con `Intl`, según el idioma.
- No se decide aquí qué idioma ve cada persona: está abierto en PROP-001.

## Consecuencias

### Positivas

- Un idioma nuevo es una carpeta de plantillas y su registro.
- Cambiar un texto no toca los componentes.

### Negativas / compromisos

- Leer un componente exige mirar su plantilla.
- El portal y la cuenta usan herramientas de traducción distintas.
- Cada idioma suma unos 3 KB comprimidos al inicio de sesión.

### Riesgos

- Un idioma más puede superar el límite de NFR-004: hoy se cargan 144 KB de 150 → **Mitigación**: antes de sumar el segundo, medir y, si hace falta, descargar solo el idioma elegido.
- Un valor recibido puede parecer una plantilla → **Mitigación**: i18next no interpreta los valores y React los escapa; una prueba lo comprueba.
- Las descripciones de los permisos y los correos los escribe el motor en español → **Mitigación**: pendiente en PROP-001.

## Cumplimiento

- Ningún componente contiene textos propios; lo comprueba `tests/i18n.test.ts`. La excepción es el aviso sin JavaScript de `index.html`.
- Todos los idiomas tienen las mismas claves, variables y etiquetas; lo comprueba la misma prueba.
- Las plantillas no se piden a otro servicio ni a otro origen.
- El inicio de sesión respeta NFR-004.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` y Claude |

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
| 0.2 | 2027-01-01 | Aceptación por `briancastro-bc`. Por ahora solo se mantiene el español: las plantillas son la fuente única de los textos |
