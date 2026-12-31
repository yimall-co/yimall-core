# Feature: web · definición de la landing (documentación y mockups)

- **Objetivo:** definir el portal web de Yimall antes de codificar: SPEC, historias de usuario, ADR propias y mockups.
- **Rama y entrega:** `feat/web`; **sin commits** (`CLAUDE.md`: todo cambio lo revisa y confirma una persona).
- **Pruebas:** no hay código; se verifican enlaces, trazabilidad y mockups en el navegador. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

| ID | Requisito | Fuente |
| --- | --- | --- |
| S1 | «el portal web para landing debe estar en React con nextjs en su version mas reciente», «App Router», «Estara en el monorepo en apps/web» | Usuario |
| S2 | «priorizar mobile first con diseño adaptativo (una pagina tiene 2 componentes: mobile, desktop y table) en base al dispositivo se carga uno u otro» | Usuario |
| S3 | «enfoque puntual en SEO, priorizar aparecer en los primeros resultados de busqueda, lazy loading, cache de imagenes, carga diferida, primera pinta rapida. Define lo anterior como adrs propias del portal» | Usuario |
| S4 | «experiencia interactiva diferente, utilizando librerias como Three.js, base ui con shadcn para componentes, React bits» | Usuario |
| S5 | «Lo primero [...] es la documentacion espefica para las SPEC e historias de usuario y las ADR»; «La documentacion de la web definela en docs/brain/web» | Usuario |
| S6 | «Lo segundo es definir los mockups con el MCP de Figma. Dejar alli como se verian las pantallas» | Usuario |
| S7 | «todo lo relacionado a UI/UX (esto definelo como ADR) utiliza las skills de Emil Kowalski teniendo en cuenta el uso de: apple design, mobile native, glassmorphism, bento grid, gradient mesh, grain, liquid glass» | Usuario |
| S8 | «Recuerda que inicialmente es documentacion y mockups» | Usuario |
| S9 | «Revisa las referencias [...]: https://dontboardme.com/, https://adamperlis.com/» | Usuario |
| S10 | «STEPPER en el formulario de contacto [...] Cada paso pide un dato y va motivando el usuario a continuar (define eso como una ADR)» | Usuario |
| S11 | «una intro u onboarding llamativo donde se muestre una animacion de la marca, como uniendose y posteriormente dando paso a la UI» | Usuario |
| S12 | «Implementa iconos como lucide, radix icons, heroicons» | Usuario |
| S13 | «agrega sonidos a la pagina, permite que se puedan desactivar tanto las animaciones como los sonidos» | Usuario |

## ADR aplicables y cumplimiento

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | `web` no es un servicio backend. WEB-ADR-001 limita su código de servidor a renderizar y a entregar el formulario |
| ADR-002, ADR-003, ADR-004, ADR-005 | No aplican: el portal no tiene base de datos ni eventos entre contextos |

## Decisiones del usuario en la sesión interactiva (2026-12-31)

| ID | Decisión |
| --- | --- |
| D-01 | Efectos dosificados: manda la convergencia; 3D solo en el hero, glass solo en capas flotantes, mesh y grain de fondo en gama morada, bento en servicios y productos. El logo nunca lleva efectos. |
| D-02 | Mockups en HTML para validar la dirección y después en Figma, cuando el MCP esté conectado. |
| D-03 | MVP: landing, 3 páginas de servicio, página de caso, legales y 404. División aprobada. |
| D-04 | No hay material real de portafolio: los mockups usan muestras rotuladas; casos y productos quedan ocultos. |
| D-05 | Contacto: formulario corto a `hola@yimall.co` y WhatsApp, sin base de datos. Proveedor de envío: por decidir. |
| D-06 | Español en la raíz e inglés en `/en`. |
| D-07 | Hosting en Vercel. Analítica sin cookies y Google Search Console. |
| D-08 | Rendimiento: umbral de Google (LCP 2,5 s, INP 200 ms, CLS 0,1) y Lighthouse de 90 o más. |

## Tasks

- [x] T1 ADR propias `WEB-ADR-001` a `008` e índices (S1 a S4, S7). Inline.
- [x] T2 README, SPEC, historias y propuestas en `docs/brain/web` (S5). Inline.
- [x] T3 Mockups en HTML: inicio en móvil, tableta y escritorio, servicio y caso (S6, S7). Inline.
- [x] T5 Intro, *stepper*, iconos, sonido y controles: ADR 009 a 011, SPEC 0.2.0 y mockups (S9 a S13). Inline.
- [ ] T4 Mockups en Figma (S6). Bloqueada: el usuario instaló el plugin de Figma, pero la sesión aún no ve sus herramientas; el estilo visual ya está aprobado.

## Log

- L1 (2026-12-31), petición original: «Actua como senior fullstack developer, senior software architect. Vamos a implementar la landing page de Yimall basandonos en el trabajo de marca (docs/brand), la documentacion y el contexto general que tienes acerca de Yimall. Lo primero es que el portal web para landing debe estar en React con nextjs en su version mas reciente, priorizar mobile first con diseño adaptativo (una pagina tiene 2 componentes: mobile, desktop y table) en base al dispositivo se carga uno u otro. Deber tener un enfoque puntual en SEO, priorizar aparecer en los primeros resultados de busqueda, lazy loading, cache de imagenes, carga diferida, primera pinta rapida. Define lo anterior como adrs propias del portal. La app web de la landing tendra todo lo que ofrecera Yimall como empresa. Estara en el monorepo en apps/web. A tener en cuenta: - La idea es ofrecer una experiencia interactiva diferente, utilizando librerias como Three.js, base ui con shadcn para componentes, React bits. - Lo primero que vamos a definir antes de codificar es la documentacion espefica para las SPEC e historias de usuario y las ADR, sigue los lineamientos del workflow actual para saber como actuar y cargar las skills necesarias. - Lo segundo es definir los mockups con el MCP de Figma. Dejar alli como se verian las pantallas. - Framework principal es React con Nextjs en la ultima version y App Router. - La documentacion de la web definela en docs/brain/web - Para los mockups y todo lo relacionado a UI/UX (esto definelo como ADR) utiliza las skills de Emil Kowalski teniendo en cuenta el uso de: apple design, mobile native, glassmorphism, bento grid, gradient mesh, grain, liquid glass. En caso de haber dudas, genera una sesion interactiva para resolverlo en directo. Recuerda que inicialmente es documentacion y mockups.»
- L2 (2026-12-31), evidencia: 48 FR, 11 NFR y 9 BR, todos cubiertos por 15 historias en `draft`; 5 propuestas; 8 ADR en `Propuesto`; 14 preguntas abiertas. Mockups: 4 páginas por 3 presentaciones, medidas a 320, 390, 640, 768, 820, 1024 y 1440 px en Chrome.
- L3 (2026-12-31), por revisar: las opciones de los ADR que el usuario no eligió en la sesión las redactó el agente. ADR-001 deja una duda de interpretación, registrada en WEB-ADR-001.
- L4 (2026-12-31), petición del usuario: «Actua como experto en UI/UX, vamos a hacer algunas modificaciones en la UI tomando como referencias aspectos de ingenieria: - Revisa las referencias para tener en cuenta que se busca en el diseño: https://dontboardme.com/, https://adamperlis.com/, - Aplica componentes como STEPPER en el formulario de contacto, para que el usuario le entretenga rellenarno y no sea informacion de golpe. Cada paso pide un dato y va motivando el usuario a continuar (define eso como una ADR) - Al principio la idea es que haya una intro u onboarding llamativo donde se muestre una animacion de la marca, como uniendose y posteriormente dando paso a la UI. - Implementa iconos como lucide, radix icons, heroicons - Utiliza motions que, agrega sonidos a la pagina, permite que se puedan desactivar tanto las animaciones como los sonidos.»
- L5 (2026-12-31), evidencia: 56 comprobaciones de interacción y 36 de desbordamiento en Chrome sin fallos. Sin verificar: cómo suenan los sonidos, el LCP con la intro y teléfonos reales.
- L6 (2026-12-31), petición del usuario: «Déjalo apagado por defecto y actualiza la ADR». Cambian WEB-ADR-011 (0.2), SPEC (0.2.1, FR-060), US-017 y los mockups.
- L7 (2026-12-31), petición del usuario: «Pasa los mockups a la carpeta de assets, utiliza el formato de apps, quedaria assets/web». Los mockups pasan a `docs/assets/web/mockups/`.
- L8 (2026-12-31), petición del usuario: «no me convencen los enlaces o botones de accion secundarios del mockup; por ejemplo el cambio de idioma con el text underline [...] No solo para al cambio de lenguaje, que deberia ser un switcher». Cambian los mockups, WEB-ADR-006 (0.3), WEB-ADR-011 (0.3), US-009 y US-017.
- L9 (2026-12-31), petición del usuario: «el logo completo no compagina bien con los elementos, considero que el logo completo deberia aparecer en el loading inicial con una animacion rapida y luego el elemento quede como representando la pagina, el elemento sale del logo y se posiciona en la parte superior, esa seria la animacion que quiero aplicar con three.js. De momento apruebo el estilo visual, luego hacemos cambios respecto a la implementacion.» Cambian los mockups, las ADR 004, 006, 007, 010 y 011, y la SPEC (0.3.0).
- L10 (2026-12-31), petición del usuario: «Apruebo las ADR, las user-stories, la SPEC y las proposals.» Quedan 11 ADR en `Aceptado`, la SPEC en 1.0.0, 7 historias en `ready` y 10 en `draft` por preguntas abiertas. Las propuestas siguen fuera del MVP.
- L11 (2026-12-31), sesión interactiva: entregables de cada servicio (sin anuncios pagados), lanzamiento como oferta de entrada y cuarta opción del paso 1, frase de Marketing «Hacemos que te encuentren y te elijan», WCAG 2.2 AA y últimas 2 versiones de los navegadores. SPEC 1.1.0; pasan a `ready` US-002, US-011 y US-015.
- L12 (2026-12-31), sesión interactiva: textos en inglés aprobados («Apruebo los textos en inglés, sigamos con el formulario»), límites amplios, filtro antispam invisible, servicio de envío como Resend (WEB-ADR-012, `Propuesto`) y conservación de 12 meses. SPEC 1.2.0; pasan a `ready` US-006 y US-009.
- L13 (2026-12-31), petición del usuario: «Acepto la WEB-ADR-012 y los valores del antispam». WEB-ADR-012 en `Aceptado`, SPEC 1.3.0 y US-007 en `ready` (13 de 17).
- L14 (2026-12-31), petición del usuario: «busco algo mas interactivo y dinamico con Bento Grid, Liquid Glass, Glassmorphism, grain, etc...». En sesión interactiva aprueba cinco cambios de `DESIGN.md` y todas sus reglas *Proposed*. Pide además: «Confirmo la aclaración del vidrio, redacta la WEB-ADR-013». Queda en `Propuesto`, para sustituir a la WEB-ADR-006 y a D-01 cuando se acepte. Pendiente después: SPEC, historias, mockups y manual de marca.
- L15 (2026-12-31), petición del usuario: «Apruebo el mesh quieto y acepto la WEB-ADR-013». WEB-ADR-013 en `Aceptado` y WEB-ADR-006 sustituida; D-01 deja de regir. SPEC 1.4.0 (FR-062 a FR-064), US-001, US-002, US-004, US-005 y US-015, y mockups actualizados. Evidencia en Chrome sin interfaz: 12 comprobaciones de ancho sin desbordes, recortes ni textos encimados. Sin verificar: Safari, Firefox y teléfonos reales. Pendiente: aprobar los mockups y contrastar el manual de marca.
- L16 (2026-12-31), petición del usuario: «Por ultimo y para terminar este tema, contrasta el manual y apruebo los cambios.» Mockups y texto del hero en español aprobados. Manual de marca corregido desde su fuente (31 páginas) y `website.jpg` exportado de nuevo. Pendiente: `home-phone-2.jpg`, que no tiene fuente editable, y el texto del hero en inglés.
- Siguiente paso: T4 (Figma) y resolver las preguntas que bloquean historias.
