# Feature: web · implementación del portal (`apps/web`)

- **Objetivo:** implementar el MVP del portal definido en `docs/brain/web`, con la marca de `docs/brand` y los mockups como referencia (no como definición completa).
- **Rama y entrega:** `feat/web`; **sin commits** (`CLAUDE.md`: todo cambio lo revisa y confirma una persona).
- **Pruebas:** Vitest (`pnpm test`), Playwright (`pnpm e2e`), `pnpm typecheck`, `pnpm lint`, `pnpm build`; todo desde `apps/web`. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

Los requisitos normativos viven en [SPEC de landing](../../docs/brain/web/landing/SPEC.md) (v1.4.0) y en sus 17 historias; aquí no se reescriben.

| ID | Alcance | Fuente |
| --- | --- | --- |
| S1 | «Inicia con la implementacion tecnica del portal web apps/web» | Usuario (L1) |
| S2 | «Basate en toda la documentacion de docs/brain/web y el manual de marca docs/brand» | Usuario (L1) |
| S3 | «El mockup esta en docs/assets/web. [...] es un punto de referencia principal pero no es la definicion completa» | Usuario (L1) |
| S4 | «aplica todas las ADR y estructura el proyecto de la mejor forma» | Usuario (L1) |
| S5 | Inicio, navegación, pie, servicios, casos, productos y legales: FR-001 a FR-019, FR-048, FR-061, FR-062 | SPEC, US-001 a US-005, US-013 |
| S6 | Contacto por pasos, entrega y antispam: FR-020 a FR-028, FR-052 a FR-056, BR-009, BR-013, NFR-010 | US-006 a US-008 |
| S7 | Idiomas, SEO y presentaciones: FR-029 a FR-042 | US-009 a US-011 |
| S8 | Preferencias, intro, hero 3D, sonido y accesibilidad: FR-043 a FR-045, FR-049 a FR-051, FR-057 a FR-060, FR-063, FR-064 | US-001, US-015 a US-017 |
| S9 | Rendimiento, analítica y calidad: FR-046, FR-047, NFR-001 a NFR-011 | US-012, US-014 |

## ADR aplicables y cumplimiento

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | El portal es presentación, no un servicio backend: su código de servidor renderiza, elige presentación y entrega el formulario |
| ADR-002 a ADR-005 | No aplican: sin base de datos ni eventos entre contextos |
| WEB-ADR-001 | Next.js 16.5.3 fijado, App Router, TypeScript, sin `pages/`, *Server Components* por defecto, sin persistencia |
| WEB-ADR-014 (sustituye a 002) | `proxy.ts` reescribe a variantes `mobile`/`tablet`/`desktop` prerenderizadas; misma URL; móvil por defecto; contenido único |
| WEB-ADR-015 (sustituye a 003) | Español en la raíz, inglés en `/en`; metadatos, canónica, `hreflang`, sitemap y JSON-LD nativos |
| WEB-ADR-004 | Todo estático salvo el envío; 3D, intro y efectos con importación dinámica; fuente propia WOFF2 |
| WEB-ADR-005 | Base UI y Tailwind; solo tokens de `DESIGN.md`; Lucide importado uno a uno |
| WEB-ADR-007 | Three.js solo en intro y hero, una escena a la vez, sobre un hero estático completo |
| WEB-ADR-008 | Vercel Analytics y Speed Insights sin cookies; vistas previas sin indexar; secretos en variables de entorno |
| WEB-ADR-009 | Cinco pasos, foco en la pregunta, sin botón desactivado, respuestas solo en memoria, formulario completo sin JavaScript |
| WEB-ADR-017 (sustituye a 010) y 011 | Intro de 2,5 s o menos que se salta; sonido apagado; controles visibles y recordados |
| WEB-ADR-012 | Puerto de entrega propio con adaptador de Resend; confirmación solo si el proveedor acepta |
| WEB-ADR-013 | Un momento protagonista por sección; límites de vidrio, mesh y mango |

## Decisiones del usuario (2026-12-31)

| ID | Decisión |
| --- | --- |
| D-01 | Gestor de paquetes: **pnpm** (cierra el punto de acción de WEB-ADR-001) |
| D-02 | **Autorizada** la versión 3D de las piezas del símbolo en el hero (responde OQ-008) |
| D-03 | BR-013: límite en memoria del servidor más una regla de Vercel Firewall al desplegar; sin proveedores nuevos |

## Supuestos (no confirmados)

- Los textos en inglés que la SPEC no fija son propuestas por aprobar (BR-008).
- Sin número de WhatsApp (OQ-002) no se muestra ningún enlace de WhatsApp.
- Las páginas legales se publican como pendientes, sin indexar, hasta tener texto legal (OQ-005).
- El hero usa muestras hechas con la propia marca hasta tener piezas reales (OQ-003).

## Tasks

| ID | Tarea | Specs | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T1 | Base del proyecto, herramientas, tokens, fuente y activos | S4, S9 | inline | hecho |
| T2 | Contenido único es/en, rutas, `proxy.ts`, 404 y SEO | S7 | inline | hecho |
| T3 | Componentes, preferencias, navegación y pie | S5, S8 | inline | hecho |
| T4 | Hero, servicios, páginas de servicio, casos, productos y legales | S5 | inline | hecho |
| T5 | Stepper de contacto, entrega y antispam | S6 | inline | hecho |
| T6 | Intro Three.js y escena 3D del hero | S8 | inline | hecho |
| T7 | Analítica, rendimiento, accesibilidad y verificación integral | S9 | inline | parcial: LCP de la primera visita (L5) |

## Log

- L1 (2026-12-31), petición original: «Actua como senior frontend developer y web designer. Inicia con la implementacion tecnica del portal web apps/web. Basate en toda la documentacion de docs/brain/web y el manual de marca docs/brand. El mockup esta en docs/assets/web. Ten en cuenta que el mockup es un punto de referencia principal pero no es la definicion completa, algunas cosas pueden variar en el resultado final. Asimismo, aplica todas las ADR y estructura el proyecto de la mejor forma.»
- L2 (2026-12-31), sesión interactiva: D-01 a D-03.
- L3 (2026-12-31), evidencia: `lint` y `typecheck` limpios; 55 pruebas unitarias y 45 de navegador en verde, 1 omitida (`Vary`); build con todas las páginas prerenderizadas; axe sin violaciones en las tres presentaciones. Revisión con las skills `emil-design-eng`, `apple-design`, `mobile-native` y `review-animations`.
- L4 (2026-12-31), decisiones de implementación: (a) radios y casilla nativos, no de Base UI, para que el formulario funcione sin JavaScript (FR-056); (b) sin componentes de React Bits: la luz del cursor es CSS propio; (c) sin refracción *liquid glass*, que WEB-ADR-013 define como opcional; (d) la escena 3D solo se carga con puntero fino; (e) el pie suma un enlace «Servicios» para que las tres presentaciones tengan los mismos enlaces en el HTML; (f) un envío automatizado recibe «no se envió», nunca una confirmación falsa.
- L5 (2026-12-31), pendiente de decisión: con la intro, Lighthouse móvil da LCP 4,7 a 5,9 s y rendimiento 53 a 76 en el inicio (NFR-001, NFR-004). Sin la intro: LCP 0,8 s y 81 a 100 según la carga de la máquina. WEB-ADR-010 pide mostrar el título desde el inicio si el LCP supera 2,5 s; falta decidir cómo convive eso con la intro.
- L6 (2026-12-31), sin verificar: cabecera `Vary: User-Agent` (`next start` la reescribe; probar en una vista previa de Vercel), envío real con Resend, teléfonos reales, Safari, Firefox y Edge, y sonido audible.
- Riesgo: item 2 (antispam y secretos), item 3 (URL públicas nuevas), item 5 (dependencias y despliegue). Sin verificador independiente ni revisión nativa: no hay commits y no se lanzaron subagentes.
- Siguiente paso: resolver L5.
- L7 (2026-12-31), petición del usuario (correcciones de estructura, antes del rendimiento): «Ejecutemos algunas correciones a nivel de estructura interna. Para eso, basate en este [repositorio](https://github.com/yimall-co/ym-landing/tree/dev/apps/web) de estructura interna. A tener en cuenta:
  - Para las traducciones vamos a utilizar una libreria en este caso better-i18n con next-intl.
  - Tailwindcss esta instalado en el proyecto, pero en el globals.css tienes definido varios estilos, hay que ser congruentes con esto. Si los estilos de globals.css son necesarios, dejalos asi.
  - En el repo que te deje de ejemplo, hay un componente de device-detector; este a su vez utiliza un hook para detectar el tipo de dispositivo.
  - Cuando hago un resize manual, no se acomoda correctamente la UI para el dispositivo, ten en cuenta Tambien los mediaqueries para hacer el acople del dispositivo.
  - Para temas de animaciones y demas puedes utilizar la libreria de framer-motion (o motion)
  - Validaciones generales con zod
  - Formularios y envois de datos acoplalo con react-hook-form que funciona bien con Nextjs.
  - TanStack Query puede server perfectamente para manejo de estado, peticiones en componentes de cliente, funciona excelente con Nextjs.
  - El popup de "View in English" siempre aparece, si se cierra, no deberia volver a aparecer.
  - En el header siempre aparece servicio, que esto es un enlace. Por ahora no quiero que aparezca.
  - Es importante guardar la seleccion del idioma, con las librerias que te especifique previamente, la idea es utilizar cookies para el idioma.»
- L8 (2026-12-31), sesión interactiva: D-04 better-i18n integrado con respaldo en `messages/*.json` (aún sin proyecto `org/proyecto`); D-05 `/` redirige a `/en` solo si la persona eligió inglés con el selector.
- L9 (2026-12-31), evidencia: el defecto de *resize* se reprodujo. La composición se fijaba por *user agent* y, además, en la de escritorio angosta el margen lateral no bajaba porque una regla sin `@layer` ganaba a la *media query*.

## Tasks de la segunda entrega (L7)

| ID | Tarea | Ruta | Estado |
| --- | --- | --- | --- |
| T8 | Estructura interna según la referencia y alias de rutas | inline | hecho |
| T9 | next-intl + better-i18n, cookie de idioma y sugerencia descartable | inline | hecho |
| T10 | Detector de dispositivo con hook y *media queries* | inline | hecho |
| T11 | Estilos en utilidades de Tailwind; `globals.css` solo con lo necesario | inline | hecho |
| T12 | Formulario con react-hook-form, zod y TanStack Query; animaciones con motion | inline | hecho |
| T13 | Quitar el enlace «Servicios»; SPEC, historias y ADR `Propuesto` | inline | hecho |

## Log de la segunda entrega

- L10 (2026-12-31), evidencia: `lint` y `typecheck` limpios; 59 pruebas unitarias y 60 de navegador en verde, 1 omitida (`Vary`); build con todas las páginas prerenderizadas. Capturas revisadas en las tres composiciones y al redimensionar.
- L11 (2026-12-31), por aprobar: WEB-ADR-014, 015 y 016 en `Propuesto` (sustituyen a 002 y 003 al aceptarse). SPEC 1.5.0 y US-003, US-009 y US-011 actualizadas. Sin probar: better-i18n con un proyecto real.
- Riesgo: item 3 (URL: redirección en `/`), item 5 (dependencias). Sin verificador independiente ni revisión nativa: no hay commits y no se lanzaron verificadores.
- Siguiente paso: rendimiento (L5 y el peso de las librerías nuevas).
- L12 (2026-12-31), petición del usuario: «Sí, acepto las ADR 014, 015 y 016». Pasan a `Aceptado`; WEB-ADR-002 y 003 quedan sustituidas. WEB-ADR-016 también aplica (formulario, validación, animaciones y estilos).
- L13 (2026-12-31), petición del usuario: «Asi es, apliquemos la intro unicamente para tablet y desktop». WEB-ADR-017 (`Propuesto`, sustituye a la 010 al aceptarse), SPEC 1.6.0 y US-016. Responde L5. Evidencia: 59 unitarias y 62 de navegador; Lighthouse móvil del inicio 99 a 100, LCP 0,9 s. Risk: none (cubierto por pruebas).
- L14 (2026-12-31), petición del usuario: «Sí, acepto la WEB-ADR-017». Pasa a `Aceptado`; WEB-ADR-010 queda sustituida.
- L15 (2026-12-31), petición del usuario: «El cambio de idioma con el switcher no deberia recargar la pagina. Next intl permite cambiar el idioma sin recargar. Por otra parte, a nivel de UI y diseño, me gustaria que los fondos al cambiar las secciones fueran fluidos, no se note el cambio de color inmediato como si fuera una division recta. Añade vectores de background que conecten entre si para que se vea fluido.» Hecho: navegación en el cliente (FR-030, SPEC 1.7.0), olas entre secciones (`components/ui/bridge.tsx`) y cintas en las secciones claras; las legales solo llevan olas (DESIGN.md). Risk: none (cubierto por pruebas).
- L16 (2026-12-31), petición del usuario: «Me esta dando un error en el INIT_SCRIPT: Encountered a script tag while rendering React component. [...] Añade una animacion en el cambio de idioma, para que no se vea el cambio tan brusco.» Reproducido en `next dev` y corregido con `ui/inline-script.tsx` (guía de Next). Transición con View Transitions: barrido suave de 400 ms (un fundido cruzado superponía los dos idiomas); no se usa con las animaciones desactivadas. Risk: none (cubierto por pruebas).
- L17 (2026-12-31), petición del usuario: «El cambio de idioma debe ser apto para cuando existan mas idiomas. [...] falta implementar el cambio de tema de oscuro a claro». Investigado con `ui-research`; decisión D-06: tema claro y oscuro para todo el sitio. DESIGN.md, SPEC 1.8.0, US-009, US-015 y WEB-ADR-018 (`Propuesto`). Risk: none (cubierto por pruebas en ambos temas).
- L18 (2026-12-31), petición del usuario: «Sí, aplica la propuesta y aprueba la ADR 19». No existe una ADR 19: se tomó como la WEB-ADR-018, la única pendiente, que pasa a `Aceptado`. Iconos de cabecera: el estado lo da el icono (tachado al apagar) y el círculo solo marca interacción. Risk: none (cubierto por pruebas).
