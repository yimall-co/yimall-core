# Interventoría N.º 002 (`AUDIT-002`): marca y sistema visual

| Campo | Valor |
| --- | --- |
| **N.º de interventoría** | `AUDIT-002` |
| **Fecha de realización** | `2026-12-30` |
| **Rol** | Diseño gráfico y estrategia de marca |
| **Alcance evaluado** | `docs/brand/` (manual de 21 páginas, 20 SVG, 11 mockups, tipografía, `DESIGN.md`) y las pantallas de `apps/identity-provider` |
| **Commit evaluado** | `4e29285` (repositorio) y `e5d3cae` (submódulo `docs/brand`) |
| **Dictamen general** | **Favorable en identidad visual; condicionado en posicionamiento, archivos de marca y aplicaciones** |
| **Próximo hito de control** | Antes de diseñar la landing page |

> No revisa la lista de chequeo de `AUDIT-001`, que trata de arquitectura y sigue abierta.

## Resumen ejecutivo

**Yimall no necesita un logo nuevo. Necesita contar otra historia con el que tiene.** El símbolo, los colores y la tipografía sirven para la nueva dirección. Lo que quedó atrás es el relato: el manual y los mockups presentan una tienda en línea, no una empresa de tecnología, contenido y marketing.

| Pregunta | Respuesta |
| --- | --- |
| ¿Qué se conserva? | Símbolo, logotipo, morado profundo, morado medio, blanco cálido y Montserrat. |
| ¿Qué cambia? | El concepto de marca, los mockups, los textos y la relación con los productos. |
| ¿Qué falta? | Reglas para productos, movimiento, archivos para web y un correo oficial. |
| ¿Hacia dónde apuntar? | Lanzamiento de productos digitales: construir el software, producir el contenido y ayudar a venderlo. |
| ¿Qué es lo más urgente? | Exportar bien los logos y aprobar las reglas propuestas en `DESIGN.md`. |

La nueva lectura del nombre es la clave: **un "mall" es un solo lugar con muchos especialistas.** El manual ya dice que cada módulo del símbolo puede ser una marca, un producto o un servicio (página 11), así que el cambio de rumbo no contradice el diseño original.

## Evaluación por área

| Área | Estado | Motivo |
| --- | --- | --- |
| Símbolo | Bueno, con ajustes | Es propio y resiste tamaños pequeños. Cuesta leerlo como "Yi". |
| Paleta | Buena, incompleta | Tiene mucho contraste con el fondo claro. No tenía tonos intermedios para interfaces. |
| Tipografía | Correcta | Montserrat es legible, pero muy común. La diferencia debe venir de la escala y el peso. |
| Posicionamiento | Desactualizado | Bolsas, cajas y pantallas de compra comunican comercio electrónico. |
| Arquitectura de marca | Ausente | No había reglas para productos con marca propia. |
| Archivos | Deficiente | Lienzos con espacio vacío, dos SVG con imágenes incrustadas y nada listo para web. |
| Movimiento | Ausente | Es un vacío serio para una empresa que venderá video. |
| Aplicación en el producto | Parcial | El inicio de sesión usaba los colores, pero no el logo ni la tipografía. |

## Hallazgos

### Posicionamiento

- **H-01. El manual cuenta otra empresa.** La página 4 define la marca desde "la experiencia de compra". Frases como "Lo que quieres, directo a tu puerta" no sirven para vender software ni video.
- **H-02. El nombre puede confundir.** "Mall" lleva a pensar en un centro comercial. La landing page debe aclarar en la primera pantalla qué hace Yimall.
- **H-03. El marketplace y la empresa comparten nombre.** Si cada producto tiene su propia marca, el marketplace necesita la suya.

### Identidad visual

- **H-04. El símbolo no se lee fácilmente como "Yi".** A primera vista parece una "A". No obliga a rediseñarlo, pero el nombre escrito debe acompañarlo cuando el público no conoce la marca.
- **H-05. El elemento distintivo es débil por sí solo.** Es un cuadrado con dos esquinas redondeadas, una forma muy usada. Funciona como contenedor de los íconos de producto, mejor que como marca única. En la prueba de tamaños, el símbolo completo siguió siendo reconocible a 32 px y aceptable a 24 px. Conviene revisar la regla que lo prohíbe por debajo de 64 px.
- **H-06. Las manchas negras y los números difuminados restan calidad.** Compiten con la geometría limpia del símbolo y no pertenecen a él.
- **H-07. Los dos morados no contrastan entre sí** (1,57:1). Solo pueden combinarse como decoración.

### Archivos

- **H-08. Los logos traen espacio vacío.** El símbolo ocupa el 48 % del ancho de su lienzo SVG y el elemento distintivo el 28 %. Un símbolo configurado a 64 px se ve de unos 31 px, y se incumple el tamaño mínimo sin que nadie lo note. Los PNG también tienen márgenes desiguales.
- **H-09. `isotype-black.svg` e `isotype-white.svg` incluyen dibujos ajenos.** Junto al símbolo quedaron los tres arcos de la paleta de color, con sombras en mapa de bits. Por eso pesan 1 MB cada uno. (La primera versión de este informe decía que el símbolo no era vectorial, y sí lo es.)
- **H-10. El trazo no sigue del todo la retícula.** Algunos bordes que deberían ser rectos tienen una curva leve, visible en tamaños grandes.
- **H-11. Faltan los archivos web:** favicon, íconos de aplicación, imagen para redes y Montserrat en WOFF2.
- **H-12. Los datos de contacto no coinciden.** Los mockups muestran `yimall.com`, `yimall.com.co` y `contacto@yimall.com`. El dominio oficial es `yimall.co`.

### Aplicación en el Identity Provider

- **H-13. El encabezado escribía "Yimall" como texto,** aunque `DESIGN.md` exige usar el logo oficial. **Corregido en esta interventoría:** ahora muestra el logotipo horizontal en SVG.
- **H-14. Montserrat no se carga.** La hoja de estilos la pide, pero nadie la sirve y la política de seguridad de contenido (CSP) bloquea las fuentes. Quien no la tenga instalada ve la tipografía del sistema. La misma política impide mostrar un favicon.

## Hacia dónde apuntar

### El riesgo de ofrecer de todo

Software, video y marketing juntos pueden sonar a otra "agencia 360". La respuesta es vender un resultado que necesite las tres cosas, no un catálogo de servicios.

**Recomendación:** entrar con una oferta concreta, **el lanzamiento de un producto digital**. Incluye el software, los videos y la campaña de salida. Cada servicio se puede contratar aparte después.

### Nichos para validar

Son hipótesis: no se hizo investigación de mercado para esta interventoría.

| Prioridad | Nicho | Por qué Yimall puede ganar | Primera prueba |
| --- | --- | --- | --- |
| 1 | Empresas que van a lanzar una aplicación o un servicio digital | Un solo equipo construye el producto y prepara su salida | De 5 a 10 conversaciones con posibles clientes |
| 2 | Transporte y logística en Colombia | La especificación de Trucker ya reúne conocimiento del sector | Ofrecer una herramienta puntual a una empresa de transporte |
| 3 | Pymes que ya venden, pero tienen poca presencia digital | El contenido abre la puerta y el software llega después | Un paquete mensual de video con alcance cerrado |

### Relación entre Yimall y sus productos

Como en Meta, cada producto tiene su propia marca. Tres vínculos lo atan siempre a Yimall:

1. **La firma "de Yimall"** en la pantalla de inicio, el pie de página y la ficha de la tienda.
2. **La cuenta Yimall.** El Identity Provider es más que infraestructura: es el punto donde los usuarios de todos los productos ven la marca madre. Por eso sus pantallas llevan la marca Yimall.
3. **La base visual común:** tipografía de interfaz, espacios, colores de estado y accesibilidad.

Yimall usa el mango `#FFB23E` como único acento y cada producto tiene el suyo. Trucker no debería recibir inversión en marca todavía: su [especificación](../brain/trucker/SPEC.md#5-riesgo-de-nombre-y-marca) ya advierte un riesgo alto por el nombre.

## Plan de acción

| Prioridad | Acción | Hallazgos | Responsable |
| --- | --- | --- | --- |
| `P0` | Aprobar o ajustar las reglas marcadas como *Proposed* en [`DESIGN.md`](../brand/DESIGN.md) | H-01, H-07 | Dueño de la marca |
| `P0` | Exportar todos los logos sin espacio vacío y limpiar los dos isotipos negativos | H-08, H-09 | Hecha |
| `P1` | Enderezar los bordes del símbolo según su retícula | H-10 | Diseño |
| `P0` | Definir el correo oficial y consultar la disponibilidad de la marca en la SIC (clases 9, 35, 41 y 42, por confirmar con un abogado) | H-12 | Dueño de la marca |
| `P1` | Preparar favicon, íconos, imagen para redes y Montserrat en WOFF2 | H-11 | Hecha |
| `P1` | Decidir si las pantallas del Identity Provider sirven Montserrat y un favicon, lo que exige ampliar su CSP con `font-src 'self'` e `img-src 'self'` | H-14 | Dueño de la marca y desarrollo |
| `P1` | Reunir de tres a cinco casos reales para el portafolio | H-02 | Dueño de la marca |
| `P1` | Animar el logo a partir de la convergencia de sus tres piezas | H-04 | Diseño |
| `P2` | Reemplazar los mockups de compra por piezas de software, video y campañas | H-01, H-06, H-12 | Hecha |
| `P2` | Dar nombre propio al marketplace | H-03 | Dueño de la marca |
| `P2` | Actualizar el manual de marca | H-01, H-05, H-06 | Hecha |

### Seguimiento

El `2026-12-30`, el dueño de la marca aprobó en una sesión de revisión:

- el concepto y la relación entre las piezas del símbolo y los servicios;
- la relación entre Yimall y sus productos;
- el acento mango `#FFB23E` y los colores de interfaz;
- el símbolo desde 24 px de alto (H-05);
- la convergencia como principio de movimiento;
- la portada con el símbolo como ventana y la voz de la empresa;
- el correo `hola@yimall.co`, que cierra la definición pendiente de H-12;
- nombrar el marketplace cuando empiece su desarrollo (H-03).

Ese mismo día se exportaron de nuevo los 20 SVG y los 20 PNG de los logos, sin espacio vacío y con la misma geometría, lo que cierra H-08 y H-09. De las acciones `P0` solo queda abierta la consulta en la SIC.

También se rehízo el manual de marca (segunda edición, 29 páginas) a partir de `DESIGN.md`, que pasa a ser la referencia principal. Los mockups de la empresa muestran ahora software, video y campañas, con el dominio y el correo oficiales. Los de compra se conservan en `mockups/marketplace/`. Con esto se cierra H-12 y, en el manual y los mockups, H-01, H-05 y H-06.

Después se añadieron las versiones del logo con degradado, el paquete web (`docs/brand/web/`) y Montserrat en WOFF2, lo que cierra H-11. La lámina de color incluye ahora el mango y los colores de interfaz.

## Cambios hechos en esta interventoría

- `docs/brand/DESIGN.md`: nuevo posicionamiento, reglas para productos, movimiento, landing page y portafolio, componentes y recortes de los logos.
- `docs/brand/README.md` y `README.md`: descripción actual de Yimall y rutas corregidas.
- `apps/identity-provider`: logotipo oficial en las pantallas de autenticación.

## Cómo se midió

- El manual y los mockups se revisaron visualmente, página por página.
- Los márgenes se midieron sobre las versiones moradas de los logos, convertidas a imagen.
- Los contrastes se calcularon con la fórmula de WCAG.
- La legibilidad del símbolo es un juicio profesional. No hubo pruebas con usuarios.
