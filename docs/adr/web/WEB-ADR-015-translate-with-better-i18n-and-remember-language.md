# WEB-ADR-015: Traducir con next-intl y better-i18n, y recordar el idioma elegido

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | [WEB-ADR-003](WEB-ADR-003-design-urls-and-content-for-search.md) |
| Sustituido por | — |
| Relacionado | [WEB-ADR-001](WEB-ADR-001-use-nextjs-app-router.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (FR-029 a FR-038, FR-065) |

## Contexto

Los textos vivían en módulos TypeScript propios. El usuario pidió traducir con **better-i18n** y **next-intl**, y guardar la selección de idioma en **cookies**. WEB-ADR-003 prohíbe las redirecciones automáticas por idioma.

### Impulsores de la decisión

- Una librería de traducción en lugar de una solución propia.
- El idioma elegido se recuerda.
- Sin perder posicionamiento ni publicar textos incompletos.

## Opciones consideradas

### Opción 1: módulos de texto propios (situación anterior)

- Ventajas: sin dependencias.
- Desventajas: sin flujo de traducción.
- Resultado: descartada por el usuario.

### Opción 2: solo next-intl con JSON en el repositorio

- Ventajas: sin proveedor externo.
- Desventajas: editar un texto exige un cambio de código.
- Resultado: descartada por el usuario.

### Opción 3: next-intl con better-i18n y los JSON como respaldo

- Ventajas: se puede traducir en la plataforma y el portal funciona sin ella.
- Desventajas: suma un proveedor y dos copias de cada texto.
- Resultado: elegida.

## Decisión

Los textos se consumen con **next-intl**. Con `BETTER_I18N_PROJECT` definido, se piden a **better-i18n** y se combinan sobre `messages/es.json` y `messages/en.json`; sin él, se usan esos archivos.

Se conserva todo lo decidido en WEB-ADR-003 (una página por servicio y por caso, español en la raíz e inglés en `/en`, canónica, `hreflang`, datos estructurados y mapa del sitio) con **un ajuste**: el idioma elegido con el selector o con la sugerencia se guarda en la cookie `NEXT_LOCALE`, y abrir `/` con `NEXT_LOCALE=en` redirige a `/en`. Ninguna otra dirección redirige, y el idioma del navegador nunca lo hace.

## Consecuencias

### Positivas

- La persona vuelve al idioma que eligió.
- Los buscadores no envían cookies: ven lo mismo que antes.

### Negativas / compromisos

- La raíz puede responder con una redirección.
- Las listas (título del *hero*, entregables, datos legales) son arreglos; si la plataforma los devuelve con otra forma, se usa el texto del repositorio.

### Riesgos

- La integración con better-i18n no se ha probado con un proyecto real → **Mitigación**: punto de acción abierto; el respaldo local es el comportamiento por defecto.

## Cumplimiento

- Toda página indexable tiene título y descripción únicos, canónica propia y `hreflang` recíproco para `es`, `en` y `x-default`.
- El contenido principal está en el HTML inicial y cada página tiene un solo `h1`.
- Los datos estructurados describen solo contenido visible y real.
- Un contenido no publicado responde 404 y no figura en el mapa del sitio.
- Solo `/` redirige, y solo con una elección guardada de la persona.
- `messages/es.json` y `messages/en.json` tienen las mismas claves.
- Ningún texto visible se escribe en un componente.
- Se verifica mediante pruebas y revisión humana.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 1.0 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Crear el proyecto en better-i18n, cargar los textos y probar la integración | `briancastro-bc` | abierto |
| Confirmar plan, costo y licencia de better-i18n | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 1.0 | 2026-12-31 | Aceptación por `briancastro-bc` |
