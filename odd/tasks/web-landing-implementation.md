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
| WEB-ADR-002 | `proxy.ts` reescribe a variantes `mobile`/`tablet`/`desktop` prerenderizadas; misma URL; móvil por defecto; contenido único |
| WEB-ADR-003 | Español en la raíz, inglés en `/en`; metadatos, canónica, `hreflang`, sitemap y JSON-LD nativos |
| WEB-ADR-004 | Todo estático salvo el envío; 3D, intro y efectos con importación dinámica; fuente propia WOFF2 |
| WEB-ADR-005 | Base UI y Tailwind; solo tokens de `DESIGN.md`; Lucide importado uno a uno |
| WEB-ADR-007 | Three.js solo en intro y hero, una escena a la vez, sobre un hero estático completo |
| WEB-ADR-008 | Vercel Analytics y Speed Insights sin cookies; vistas previas sin indexar; secretos en variables de entorno |
| WEB-ADR-009 | Cinco pasos, foco en la pregunta, sin botón desactivado, respuestas solo en memoria, formulario completo sin JavaScript |
| WEB-ADR-010 y 011 | Intro de 2,5 s o menos que se salta; sonido apagado; controles visibles y recordados |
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
