# Auditoría de Instagram: `@yimall.co`

| Campo | Valor |
| --- | --- |
| Fecha | 2026-12-31 |
| Referencia | [`DESIGN.md`](../../brand/DESIGN.md) y [SPEC del portal](../../brain/web/landing/SPEC.md) |
| Revisado | Nombre, biografía, enlaces, portadas de las destacadas, los textos de las 7 publicaciones y parte de las láminas de los carruseles |
| Sin revisar | Contenido de las historias destacadas y estadísticas privadas de la cuenta |

## Resumen

**El perfil vende otra empresa.** Habla de menús digitales, comercio electrónico y componentes de PC; no menciona video ni marketing. De las 7 publicaciones, 6 usan un azul que no pertenece a la marca.

- **Lo que se conserva:** el nombre de usuario coincide con el dominio, la foto de perfil usa el símbolo oficial y la publicación más reciente ya se acerca a la identidad actual.
- **Lo más urgente:** el nombre y la biografía, porque el sitio nuevo ya está publicado y cuenta otra historia.

La cuenta tiene 23 seguidores y no publica desde el 2 de marzo de 2026. Con esa base, el costo de empezar de nuevo es muy bajo.

## Hallazgos

| ID | Hallazgo | Dónde | Severidad | Qué hacer |
| --- | --- | --- | --- | --- |
| H-01 | El dominio no tiene registros de correo (MX), así que `hola@yimall.co` no puede recibir mensajes de forma fiable. Los enlaces no resolvían en la primera revisión; ese mismo día volvieron a funcionar, y `yimall.co` ya muestra el portal nuevo. | Dominio | Alta | Configurar el correo en el DNS, hoy administrado en Vercel, y enviar un mensaje de prueba antes de publicar la dirección. |
| H-02 | El nombre mezcla «Menú digital», «Ecommerce» y «Componentes PC» con software. | Nombre | Alta | Reemplazarlo por los tres servicios. |
| H-03 | La biografía solo habla del menú digital. | Biografía | Alta | Usar la línea de apertura aprobada. |
| H-04 | Una lámina dice «Estamos en lo más alto de la transformación digital». Usa un término vetado y un superlativo sin respaldo. | 16 de febrero, lámina 2 | Alta | Archivar. |
| H-05 | «Tu marca en los primeros resultados de búsqueda» se lee como una promesa de posición. | 2 de marzo, lámina 2 | Alta | Archivar. Describir el trabajo, no garantizar el puesto. |
| H-06 | La destacada «Mercadito» recuerda al marketplace, que ya no representa a la empresa. | Destacadas | Alta | Quitarla del perfil. |
| H-07 | Seis portadas usan azul, y ninguna usa el acento mango. | Cuadrícula | Media | Archivar y empezar con la paleta oficial. |
| H-08 | El nombre aparece como «yimall», «yiMall», «Yimall» y «yimall.co». Algunas piezas lo escriben con una tipografía común en lugar del logo. | Textos y piezas | Media | Escribir siempre «Yimall» y usar los archivos oficiales del logo. |
| H-09 | Texto azul sobre negro, difícil de leer. | 7 de enero, portada | Media | Cumplir el contraste mínimo de 4,5:1. |
| H-10 | La portada cuadrada se corta en la cuadrícula: se lee «ás visibilidad». | 3 de diciembre de 2025 | Media | Diseñar en 4:5 y dejar el texto lejos de los bordes. |
| H-11 | Edificios y personas de banco de imágenes que no muestran nada hecho por Yimall. | Enero y febrero | Media | Mostrar pantallas, grabaciones y procesos reales. |
| H-12 | Frases motivacionales sin relación con la oferta. | 10 de enero | Media | Dejar de publicar ese formato. |
| H-13 | No hay ningún reel, aunque Yimall vende video. | Cuadrícula | Media | Publicar al menos un reel por semana. |
| H-14 | Errores de escritura: «Si tiendes dudas» y «busqueda». | 3 de diciembre y 2 de marzo | Baja | Revisar la ortografía antes de publicar. |

## Qué dice la poca interacción que hay

| Publicación | Tema | Comentarios | Republicaciones |
| --- | --- | --- | --- |
| 2 de marzo de 2026 | Catálogo de Alashes | 3 | 5 |
| 16 de febrero de 2026 | Lanzamiento del sitio | 0 | 5 |
| 10 de febrero de 2026 | Año nuevo | 0 | 4 |
| 10 de enero de 2026 | Frases | 0 | 3 |
| 7 de enero de 2026 | Factores de compra | 0 | 2 |
| 6 de enero de 2026 | Demo del menú | 0 | 3 |
| 3 de diciembre de 2025 | SEO | 0 | 1 |

La única publicación con comentarios es la que muestra un negocio real, y comentó ese mismo negocio. Siete publicaciones no alcanzan para sacar una conclusión, pero es una buena primera hipótesis: **mostrar trabajo real genera conversación.**

## Perfil propuesto

### Nombre

Hoy:

```text
Software empresarial | Menú digital | Ecommerce | Componentes PC
```

Propuesta:

```text
Yimall | Software, video y marketing
```

### Biografía

Hoy:

```text
👀 Aumenta tu visibilidad y haz que te conozcan.
🌐 Convierte tu menú físico en presencia digital.
👇🏻 Así se vería el menú de tu negocio.
```

Propuesta:

```text
Construimos tu producto.
Contamos su historia.
Te ayudamos a venderlo.
↓ Cuéntanos tu proyecto
```

### Resto del perfil

| Elemento | Cambio |
| --- | --- |
| Foto | Símbolo sobre morado: [`profile-photo.png`](profile/profile-photo.png). |
| Categoría | Ocultarla. «Producto/servicio» no informa nada y el nombre ya dice qué hace Yimall. |
| Enlace | Uno solo: `yimall.co`. Quitar `demo.yimall.co`: el menú digital está en pausa. |
| Botones de contacto | Correo `hola@yimall.co` cuando reciba mensajes, y WhatsApp cuando se resuelva MK-03. |
| Destacadas | «Servicios», «Trabajo» y «Preguntas», en ese orden. Crear cada una solo cuando tenga contenido real. |
| Portadas de destacadas | Una pieza del símbolo por portada, sobre morado profundo. Sin bolsas ni carritos. |
| Publicaciones fijadas | El carrusel de apertura y, cuando se publiquen, las piezas 1 y 3 del [plan de contenido](content-plan.md#apertura). |

La destacada «Clientes» pasa a llamarse «Trabajo» y solo conserva lo que cada cliente autorice. «Preguntas» se revisa, porque sus respuestas pueden describir la oferta anterior.

### Publicaciones anteriores

**Archivar las siete, sin eliminarlas.** Archivar es reversible y conserva comentarios y estadísticas. Hay que hacerlo el mismo día en que se publique la apertura, para que el perfil nunca quede vacío.

El material de Alashes vuelve después como caso propio, con autorización y sin la promesa de posición.

## Alertas legales

| Tema | Riesgo | Acción |
| --- | --- | --- |
| Resultados en Google | Prometer una posición que nadie puede garantizar. | No usar «primeros resultados» ni equivalentes. |
| Trabajo de clientes | Mostrar marca, pantallas o calificaciones sin permiso escrito. | Pedir la autorización antes de publicar (MK-02). |
| Fotografías | Se desconoce la licencia de las fotos usadas. | Comprobarla antes de reutilizarlas. |
| Nombre de la marca | La consulta en la SIC sigue pendiente, según [`AUDIT-002`](../../audit/AUDIT-002-marca-y-sistema-visual.md#plan-de-acción). | Resolverla antes de invertir en difusión. |
| Datos personales | Los mensajes pueden incluir datos de contacto. | Aplicar la política de datos cuando esté publicada. En Colombia rige la Ley 1581 de 2012. |
