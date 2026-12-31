# Mockups de la landing

| Campo | Valor |
| --- | --- |
| Estado | Aprobados el 2026-12-31, con el lenguaje visual de WEB-ADR-013; la implementación puede cambiar |
| Fecha | 2026-12-31 |
| Relacionado | [SPEC](../../../brain/web/landing/SPEC.md), [WEB-ADR-013](../../../adr/web/WEB-ADR-013-use-an-interactive-visual-language.md), [DESIGN.md](../../../brand/DESIGN.md) |

Muestran la dirección visual antes de pasarla a Figma. No son código del portal: nada de esta carpeta se copia a `apps/web`.

## Cómo verlos

Abre [`index.html`](index.html) en un navegador. Permite elegir la página, el contenido, el paso del formulario y la intro, y muestra juntas las tres presentaciones. El sonido empieza apagado: actívalo con el icono del altavoz.

| Pantalla | Presentaciones | Historias |
| --- | --- | --- |
| Inicio | Móvil, tableta y escritorio | US-001 a US-005 |
| Software, contenido y video, y marketing | Móvil, tableta y escritorio | US-002 |
| Caso | Móvil, tableta y escritorio | US-004 |
| Intro | Móvil, tableta y escritorio | US-016 |
| Contacto: cinco pasos, error de campo, envío fallido y enviado | Móvil, tableta y escritorio | US-006 a US-008 |
| Controles de sonido y animaciones | Móvil, tableta y escritorio | US-017 |
| 404 | Móvil, tableta y escritorio | US-010 |

## Qué cambia en cada presentación

| Elemento | Móvil | Tableta | Escritorio |
| --- | --- | --- | --- |
| Navegación | Barra inferior de vidrio y panel con gesto de cierre pendiente de prototipar | Barra inferior de vidrio con todos los enlaces | Barra superior de vidrio, separada del logo |
| Hero | Símbolo debajo del texto, recortado | Símbolo detrás, abajo a la derecha | Símbolo completo a la derecha |
| Servicios | Una columna | Una celda ancha y dos medias | Una celda alta y dos apiladas |
| Casos | Imagen vertical a todo el ancho | Imagen horizontal | Imagen horizontal grande |

## Dónde se usa cada efecto

| Recurso | Dónde |
| --- | --- |
| *Glassmorphism* | Navegación, panel del menú y demostración de la celda de software. La navegación pasa a opaca al cruzar esa celda |
| *Liquid glass* | Borde de la navegación y de la celda de software, solo en navegadores basados en Chromium |
| *Gradient mesh* y *grain* | Hero, encabezado de páginas internas, contacto y celda de software. Solo se mueve el de esa celda, mientras está en pantalla |
| *Bento grid* | Servicios y productos, con una celda protagonista en la forma del elemento distintivo |
| Luz del cursor | Celdas de servicios y productos. En pantallas táctiles, la celda se atenúa al tocarla |
| Entradas al hacer scroll | Una vez, solo en las demostraciones de servicios: las piezas llegan en línea recta y encajan |
| 3D | La intro usa Three.js real; la profundidad del hero está simulada con capas |

## Jerarquía de acciones

| Nivel | Aspecto | Ejemplo |
| --- | --- | --- |
| Acento | Píldora mango, una visible a la vez | «Cuéntanos tu proyecto» en el hero; al salir de pantalla, el de la navegación |
| Sólido | Píldora sólida | «Siguiente» |
| Suave | Píldora suave con el icono dentro de la hoja de la marca | «Ver el trabajo», «Prefiero WhatsApp» |
| Discreto | Sin fondo; aparece al pasar el cursor | «Atrás» |
| Enlace en un párrafo | Subrayado | «política de datos» |

El cambio de idioma es un selector de dos posiciones, y sonido y animaciones son interruptores. En el mockup, el selector solo cambia de posición: falta aprobar el resto de los textos en inglés.

## Intro con Three.js

El código está en [`intro.three.js`](intro.three.js) y se empaqueta en `intro.bundle.js` para que funcione al abrir el archivo sin servidor. Three.js tiene licencia MIT. Para volver a generarlo, instala `three` y `esbuild` y ejecuta en esta carpeta:

```sh
esbuild intro.three.js --bundle --minify --format=iife --global-name=YimallIntro --loader:.svg=text --outfile=intro.bundle.js
```

El paquete pesa 156 KB comprimido.

## Referencias

| Referencia | Qué se tomó | Qué se dejó |
| --- | --- | --- |
| [Don't Board Me](https://dontboardme.com/) | Una pregunta por paso, avance visible, titulares enormes y pocos colores | Pantalla «Loading», botón desactivado y pérdida del foco |
| [Adam Perlis](https://adamperlis.com/) | Sonido y «Saltar intro» desde el primer segundo; un solo objeto protagonista | Intro larga, botón para empezar y mascota |

## Contenido de muestra

- Los casos y los productos llevan el rótulo «Muestra» y no son reales (OQ-004). Los entregables de cada servicio sí lo son.
- El código, el video y `yimall.co` dentro del símbolo ocupan el lugar de las piezas reales del hero (OQ-003).
- Las demostraciones de cada servicio son dibujos abstractos: no muestran trabajo ni datos reales.
- Los textos sin rótulo que no vienen de `DESIGN.md` son propuestas por aprobar.

## Pendiente

- Pasar las pantallas aprobadas a Figma.
- Versión en inglés, cuando se aprueben los textos que faltan. La línea de apertura y la acción principal ya están aprobadas.
- Páginas legales, cuando existan sus textos (OQ-005).
- Revisar en teléfonos reales: solo se probaron en Chrome de escritorio.
