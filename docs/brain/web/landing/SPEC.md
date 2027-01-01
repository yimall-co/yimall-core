# SPEC: landing (portal público y portafolio de Yimall)

| Campo | Valor |
| --- | --- |
| Estado | aprobado |
| Versión | 1.8.0 |
| Responsable | `briancastro-bc` |
| Última actualización | 2026-12-31 |
| Relacionado | [README de web](../README.md), [ADR de web](../../../adr/web/README.md), [DESIGN.md](../../../brand/DESIGN.md), [AUDIT-002](../../../audit/AUDIT-002-marca-y-sistema-visual.md), [mockups](../../../assets/web/mockups/README.md) |

**Convenciones del documento.**

- Los requisitos usan la sintaxis EARS en español, siempre con "deberá".
- Un requisito marcado **(bloqueado por OQ-xxx)** no se puede implementar por completo hasta resolver esa pregunta (sección 17).
- "El portal" es el sitio público `yimall.co`, que se construirá en `apps/web`.

## 1. Resumen

El portal presenta lo que ofrece Yimall (software, contenido y video, y marketing), muestra su trabajo y convierte la visita en una conversación de ventas. Se publica en español e inglés, tiene una composición propia para móvil, tableta y escritorio, y está preparado para aparecer en los buscadores.

## 2. Planteamiento del problema

Yimall no tiene un sitio público. Hoy, una empresa que quiera contratarla no puede ver qué hace, qué trabajo ha entregado ni cómo contactarla. Además, el nombre lleva a pensar en un centro comercial (H-02 de AUDIT-002), así que la primera pantalla debe aclarar a qué se dedica.

Objetivos de este trabajo:

1. Iniciar conversaciones de venta.
2. Mostrar el trabajo de Yimall.
3. Hacer que las empresas la encuentren en los buscadores.

## 3. Objetivos y métricas de éxito

| Objetivo | Métrica | Meta | Cómo se mide |
| --- | --- | --- | --- |
| Iniciar conversaciones | Formularios enviados y clics en WhatsApp por mes | Por definir (OQ-010) | Eventos de analítica (FR-047) |
| Ser encontrada | Páginas publicadas que Google indexa | 100 % | Google Search Console |
| Ser encontrada | Posición en las búsquedas prioritarias | Por definir (OQ-009 y OQ-010) | Google Search Console |
| Cargar rápido | Core Web Vitals en móvil | NFR-001 a NFR-003 | Vercel Speed Insights |

Ninguna implementación garantiza los primeros lugares: también influyen la competencia, los enlaces externos y la calidad del contenido.

## 4. No objetivos

- Vender en línea o cobrar.
- Presentar a Yimall como un marketplace.
- Tener cuentas o inicio de sesión en el portal.

## 5. Alcance

### Dentro del alcance (MVP)

Aprobado por el usuario el 2026-12-31:

- Inicio con hero, servicios y contacto.
- Una página por servicio: software, contenido y video, y marketing.
- Página de caso de trabajo y sección de casos, ocultas hasta tener contenido real.
- Sección de productos, oculta hasta tener un producto con nombre aprobado.
- Páginas legales y página 404.
- Formulario de contacto por pasos y WhatsApp.
- Intro de marca en la primera visita, y controles de sonido y animaciones (pedidos por el usuario el 2026-12-31).
- Español e inglés.
- SEO técnico, analítica sin cookies y presentaciones para móvil, tableta y escritorio.
- Textos y casos guardados en el repositorio.

### Fuera del alcance

| Elemento | Propuesta |
| --- | --- |
| Blog | [PROP-001](proposals/PROP-001-blog.md) |
| Guardar los contactos en una base de datos | [PROP-002](proposals/PROP-002-contact-storage.md) |
| Páginas propias de cada producto | [PROP-003](proposals/PROP-003-product-pages.md) |
| Google Analytics 4 | [PROP-004](proposals/PROP-004-google-analytics-4.md) |
| Más idiomas | [PROP-005](proposals/PROP-005-additional-languages.md) |

## 6. Usuarios y actores

| Actor | Descripción | Permisos / capacidades |
| --- | --- | --- |
| Cliente potencial | Persona de una empresa que podría contratar a Yimall | Consultar todo lo publicado y enviar un contacto |
| Visitante de un producto | Persona que llega desde un producto de Yimall | Consultar todo lo publicado |
| Buscador | Programa que recorre e indexa el portal, como Googlebot | Leer las páginas publicadas |
| Equipo de Yimall | Personas que mantienen el portal y atienden los contactos | Cambiar contenido en el repositorio, recibir contactos y consultar métricas |

## 7. Glosario

| Término | Definición | Ejemplo |
| --- | --- | --- |
| Línea de servicio | Una de las tres áreas de Yimall; cada una corresponde a una pieza del símbolo | Software: base del símbolo, verbo «construir» |
| Lanzamiento | Oferta de entrada: software, contenido y salida de un producto digital con un solo equipo | «Lanzar: las tres cosas» en el formulario |
| Caso | Trabajo real publicado en el portafolio | Un software entregado a un cliente |
| Producto | Software propio de Yimall con marca propia | — |
| Acción principal | Botón que lleva al formulario | «Cuéntanos tu proyecto» |
| Presentación | Composición de una página para un tipo de dispositivo | Móvil, tableta o escritorio |
| Hero | Primera pantalla de la página de inicio | — |
| Convergencia | Movimiento de marca: las piezas llegan en línea recta y encajan | Entrada del símbolo en el hero |
| Elemento distintivo | Bloque central del símbolo, con forma de hoja; marca de la página en la navegación | `element-warm-white.svg` |
| Intro | Animación de apertura en la que se arma el logo completo y su elemento distintivo pasa a la navegación | Primera visita a `/` |
| *Stepper* | Formulario dividido en pasos, con una pregunta obligatoria en cada uno | «Paso 2 de 5» |
| LCP | Tiempo hasta mostrar el elemento principal de la pantalla | 2,1 s |
| INP | Tiempo de respuesta a las interacciones | 120 ms |
| CLS | Medida de los saltos visuales inesperados | 0,03 |
| Percentil 75 | Valor que cumple al menos el 75 % de las visitas | — |
| `hreflang` | Etiqueta que indica a los buscadores las versiones de idioma de una página | `es`, `en`, `x-default` |
| URL canónica | Dirección que los buscadores deben tratar como la original | `https://yimall.co/en` |

## 8. Supuestos, restricciones y dependencias

- **Supuestos:** ninguno sin confirmar; lo pendiente está en la sección 17.
- **Restricciones:** decisiones de marca de `DESIGN.md`; ADR de `web`; no se publican datos inventados; el correo oficial es `hola@yimall.co`.
- **Dependencias:** Vercel, Google Search Console, WhatsApp, el servicio de envío de correo (WEB-ADR-012) y el material real de portafolio (OQ-003 y OQ-004).

## 9. Descripción de la solución

La persona entra y entiende en la primera pantalla qué hace Yimall. Puede explorar los servicios, ver trabajo real y contar su proyecto desde cualquier página, por formulario o por WhatsApp.

### Mapa del sitio

| Página | Español | Inglés | Se publica |
| --- | --- | --- | --- |
| Inicio | `/` | `/en` | Siempre |
| Software | `/servicios/software` | `/en/services/software` | Siempre |
| Contenido y video | `/servicios/contenido-y-video` | `/en/services/content-and-video` | Siempre |
| Marketing | `/servicios/marketing` | `/en/services/marketing` | Siempre |
| Caso | `/trabajo/<caso>` | `/en/work/<case>` | Cuando el caso es real y está autorizado |
| Política de datos | `/legal/privacidad` | `/en/legal/privacy` | Siempre |
| Términos de uso | `/legal/terminos` | `/en/legal/terms` | Siempre |

Las rutas son una propuesta y pueden ajustarse con la investigación de palabras clave (OQ-009).

### Oferta

Confirmada por el usuario el 2026-12-31. La oferta de entrada es el **lanzamiento de un producto digital**; cada servicio también se contrata por separado.

| Línea | Frase | Entregables |
| --- | --- | --- |
| Software | «Construimos aplicaciones y sistemas a tu medida.» | Aplicaciones web y móviles; sistemas internos; integraciones y automatización, incluidos bots de WhatsApp; sitios web y tiendas |
| Contenido y video | «Contamos tu historia con guion, grabación y edición.» | Videos cortos para redes; videos de producto; animación y *motion graphics*; textos y guiones |
| Marketing | «Hacemos que te encuentren y te elijan.» | Estrategia de lanzamiento; gestión de redes sociales; posicionamiento en buscadores |

### Textos aprobados en dos idiomas

| Texto | Español | Inglés |
| --- | --- | --- |
| Línea de apertura | «Construimos tu producto. Contamos su historia. Te ayudamos a venderlo.» | «We build your product. We tell its story. We help you sell it.» |
| Acción principal | «Cuéntanos tu proyecto» | «Tell us about your project» |

El resto de los textos en inglés se aprueba antes de publicar (BR-008).

### UX/UI

- Lenguaje visual y límites de los efectos: [WEB-ADR-013](../../../adr/web/WEB-ADR-013-use-an-interactive-visual-language.md).
- Pantallas: [mockups](../../../assets/web/mockups/README.md).

## 10. Requisitos funcionales

### Inicio y navegación

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-001 | El portal deberá presentar en el inicio, en este orden, el hero, los servicios, el trabajo seleccionado, los productos y el contacto, omitiendo las secciones sin contenido publicado. | Orden definido en DESIGN.md | prueba |
| FR-002 | El hero deberá mostrar la línea de apertura aprobada en el idioma de la página (sección 9), un texto que nombre a Yimall y los tres servicios, y la acción principal. | Aclarar quién es Yimall y a qué se dedica | prueba |
| FR-003 | El hero deberá mostrar las tres piezas del símbolo como ventanas, cada una con una muestra de trabajo de su línea de servicio **(bloqueado por OQ-003)**. | Idea central de la marca | demostración |
| FR-004 | El hero deberá mantener las piezas del símbolo en su posición final después de la intro, sin repetir la convergencia al desplazarse. | Regla de movimiento | demostración |
| FR-005 | Mientras la escena 3D o el video del hero no estén listos, el portal deberá mostrar el texto y una imagen fija equivalente. | Primera pinta rápida | prueba |
| FR-006 | Donde el hero incluya video, el portal deberá reproducirlo sin sonido y ofrecer un control para pausarlo. | Regla de marca y accesibilidad | prueba |
| FR-007 | La sección de servicios deberá presentar cada línea con su pieza del símbolo, su verbo, lo que se entrega, una demostración y un enlace a su página. | Mostrar la oferta | prueba |
| FR-062 | Cuando la persona pase el cursor sobre una celda de servicio o la toque, el portal deberá responder de forma visible, sin que haga falta esa acción para leer lo que se entrega. | Página interactiva sin información oculta | prueba |
| FR-061 | La sección de servicios deberá presentar primero el lanzamiento de un producto digital como oferta de entrada e indicar que cada servicio se contrata también por separado. | Diferenciarse de una agencia que ofrece de todo | prueba |
| FR-008 | El portal deberá mostrar en todas las páginas una navegación con el elemento distintivo como enlace al inicio, los enlaces a las secciones publicadas (por ahora, sin «Servicios»), el cambio de idioma y la acción principal. | Llegar al contacto desde cualquier punto | prueba |
| FR-009 | El portal deberá mostrar en todas las páginas un pie con el logo completo, el correo oficial, WhatsApp, las páginas legales y el cambio de idioma. | Contacto y obligaciones legales | prueba |

### Intro

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-049 | Cuando la persona abra el inicio por primera vez en su navegador desde una ventana de 640 px o más, el portal deberá mostrar una intro de 2,5 segundos o menos en la que se arma el logo completo y su elemento distintivo se desplaza hasta la navegación. | Presentar la marca | prueba |
| FR-050 | Cuando la persona toque la página, se desplace, pulse una tecla o active «Saltar intro», el portal deberá terminar la intro de inmediato. | No hacer esperar | prueba |
| FR-051 | El portal deberá omitir la intro en las visitas siguientes y ofrecer en el pie del inicio un control para repetirla en ventanas de 640 px o más. | No cansar a quien vuelve | prueba |

### Servicios, casos y productos

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-010 | El portal deberá tener una página para cada una de las tres líneas de servicio. | Una página por intención de búsqueda | prueba |
| FR-011 | Cada página de servicio deberá explicar qué entrega Yimall en esa línea y mostrar la acción principal. | Iniciar la conversación | inspección |
| FR-012 | Donde existan casos publicados de un servicio, su página deberá enlazarlos. | Respaldar la oferta con trabajo real | prueba |
| FR-013 | Cuando la acción principal se active desde una página de servicio, el portal deberá preseleccionar ese servicio en el formulario. | Reducir pasos | prueba |
| FR-014 | Cada página de caso deberá mostrar el problema, lo que hizo Yimall, el resultado y los servicios involucrados. | Estructura definida en DESIGN.md | prueba |
| FR-015 | Mientras no exista ningún caso publicado, el portal deberá ocultar la sección de casos y sus enlaces. | No mostrar secciones vacías | prueba |
| FR-016 | Si se solicita la dirección de un caso no publicado, entonces el portal deberá responder con la página 404. | No exponer borradores | prueba |
| FR-017 | Donde un caso corresponda a un producto de Yimall, el portal deberá rotularlo como trabajo propio. | Transparencia | inspección |
| FR-018 | Mientras no exista un producto con nombre aprobado, el portal deberá ocultar la sección de productos y sus enlaces. | Trucker y el marketplace no se pueden publicar | prueba |
| FR-019 | Donde existan productos publicados, el portal deberá mostrar de cada uno el ícono, el nombre, una descripción de una línea y la firma «de Yimall». | Arquitectura de marca | prueba |

### Contacto

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-020 | El formulario deberá pedir los datos de la sección 12. | Contexto suficiente con pocos campos | prueba |
| FR-021 | Si falta un campo obligatorio o su formato no es válido, entonces el portal deberá señalar el campo, explicar cómo corregirlo y conservar lo escrito. | Evitar que la persona abandone | prueba |
| FR-022 | Cuando la persona envíe un formulario válido, el portal deberá entregarlo a `hola@yimall.co`. | Canal elegido | prueba |
| FR-023 | Cuando el correo sea aceptado para su entrega, el portal deberá confirmar el envío a la persona. | Dar certeza | prueba |
| FR-024 | Si el envío falla, entonces el portal deberá informarlo, conservar lo escrito y ofrecer WhatsApp y el correo oficial. | No perder el contacto | prueba |
| FR-025 | Mientras un envío esté en curso, el portal deberá impedir que se envíe otra vez. | Evitar duplicados | prueba |
| FR-026 | El formulario deberá pedir la autorización de tratamiento de datos con una casilla desmarcada y un enlace a la política. | Consentimiento explícito | prueba |
| FR-027 | Si el portal identifica un envío como automatizado, entonces deberá descartarlo sin enviar el correo. | Evitar spam | prueba |
| FR-052 | El formulario deberá presentarse en cinco pasos con una pregunta obligatoria cada uno, e indicar el paso actual y el total. | No mostrar todo de golpe | prueba |
| FR-053 | Cuando la persona responda de forma válida y avance, el portal deberá mostrar el paso siguiente y llevar el foco a su pregunta. | Continuidad con teclado y lector de pantalla | prueba |
| FR-054 | Cuando la persona vuelva a un paso anterior, el portal deberá conservar todas las respuestas. | Corregir sin perder nada | prueba |
| FR-055 | Cuando la persona avance un paso, el portal deberá acercar las piezas del símbolo y unirlas al confirmar el envío. | Motivar a terminar | demostración |
| FR-056 | Si el navegador no ejecuta JavaScript, entonces el portal deberá ofrecer todos los campos en un solo formulario. | Que el contacto siempre funcione | prueba |
| FR-028 | El portal deberá ofrecer un enlace que abra una conversación con el WhatsApp oficial de Yimall **(bloqueado por OQ-002)**. | Canal elegido | prueba |

### Idiomas y buscadores

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-029 | El portal deberá servir el español desde la raíz y el inglés bajo `/en`. | Decisión del usuario | prueba |
| FR-030 | Cuando la persona cambie de idioma, el portal deberá abrir la página equivalente en el otro idioma sin recargar el documento, conservando la posición y lo escrito en el formulario. | No perder el lugar | prueba |
| FR-031 | Si el idioma preferido del navegador es el otro idioma disponible, entonces el portal deberá sugerir el cambio sin redirigir, y no volverá a sugerirlo después de cerrado o de que la persona elija un idioma. | La dirección visitada se respeta | prueba |
| FR-065 | Cuando la persona elija un idioma, el portal deberá recordarlo en una cookie y, al abrir `/`, llevarla a la versión elegida (WEB-ADR-015). | Guardar la elección | prueba |
| FR-066 | El portal deberá ofrecer los temas «Sistema», «Claro» y «Oscuro» para todo el sitio, seguir al sistema mientras la persona no elija y recordar la elección (WEB-ADR-018). | Lectura cómoda | prueba |
| FR-067 | El selector de idioma deberá admitir cualquier número de idiomas: un menú en la cabecera y enlaces a la vista en el pie, con cada idioma escrito en su propio idioma. | Sumar idiomas sin rediseñar | prueba |
| FR-032 | Cada página publicada deberá tener título, descripción y URL canónica propios. | SEO | prueba |
| FR-033 | Cada página publicada deberá declarar sus versiones en español, en inglés y por defecto con `hreflang`. | SEO en dos idiomas | prueba |
| FR-034 | El portal deberá ofrecer un mapa del sitio que contenga solo páginas publicadas. | Descubrimiento | prueba |
| FR-035 | Cada página publicada deberá incluir datos estructurados que describan solo su contenido visible. | SEO sin datos inventados | prueba |
| FR-036 | Cada página publicada deberá declarar el título, la descripción y la imagen que se muestran al compartirla. | Difusión en redes y chats | prueba |
| FR-037 | El portal deberá incluir el contenido principal y los enlaces en el HTML inicial. | Lectura sin JavaScript | prueba |
| FR-038 | Si se solicita una dirección inexistente, entonces el portal deberá responder con código 404 y una página con enlace al inicio. | Evitar páginas falsas en el índice | prueba |

### Presentaciones y preferencias

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-039 | Cuando se solicite una página, el portal deberá entregar la presentación del tipo de dispositivo y cambiarla cuando el ancho de la ventana cruce 640 o 1024 px (WEB-ADR-014). | Diseño adaptativo | prueba |
| FR-040 | Si no se puede determinar el tipo de dispositivo, entonces el portal deberá entregar la presentación móvil. | *Mobile first* | prueba |
| FR-041 | Las tres presentaciones de una página deberán tener la misma URL, los mismos textos, enlaces, metadatos y datos estructurados. | Paridad exigida por Google | prueba |
| FR-042 | Cada presentación deberá poder usarse en cualquier ancho desde 320 px, sin desplazamiento horizontal de la página. | Ventanas angostas y detección imperfecta | prueba |
| FR-043 | Mientras las animaciones estén desactivadas, el portal deberá mostrar el estado final de las animaciones, no reproducir video ni intro automáticamente y no seguir el cursor. | Accesibilidad | prueba |
| FR-057 | El portal deberá ofrecer en todas las páginas un control para el sonido y otro para las animaciones. | Decisión del usuario | prueba |
| FR-060 | El portal deberá mantener el sonido apagado hasta que la persona lo active. | No sorprender con sonidos | prueba |
| FR-058 | El portal deberá recordar en el navegador la elección de sonido y animaciones. | No repetir la elección | prueba |
| FR-059 | Cuando la persona realice una acción que tenga sonido, el portal deberá reproducirlo durante 0,5 segundos o menos, si el sonido está activado. | Confirmar la acción sin interrumpir | prueba |
| FR-063 | Mientras las animaciones estén desactivadas o un fondo en movimiento quede fuera de la pantalla, el portal deberá detener ese fondo. | Accesibilidad y consumo del equipo | prueba |
| FR-064 | Mientras la escena 3D del hero esté activa, el portal deberá mantener quieto el fondo del hero. | Fluidez en teléfonos | prueba |
| FR-044 | Mientras la persona prefiera menos transparencia o más contraste, o el navegador no admita el efecto, el portal deberá mostrar opacas las superficies translúcidas. | Legibilidad | prueba |
| FR-045 | Si el navegador no admite WebGL o la persona activó el ahorro de datos o el movimiento reducido, entonces el portal deberá conservar la imagen fija del hero y no cargar la intro ni la escena 3D. | Funcionar en cualquier equipo | prueba |

### Medición y páginas legales

| ID | Requisito | Justificación | Verificación |
| --- | --- | --- | --- |
| FR-046 | El portal deberá registrar las visitas por página sin cookies de seguimiento. | Medir sin aviso de cookies | prueba |
| FR-047 | Cuando un formulario se envíe con éxito o se active WhatsApp, el portal deberá registrar el evento con la página, el idioma y el servicio, sin datos personales. | Medir contactos | prueba |
| FR-048 | El portal deberá publicar la política de tratamiento de datos y los términos de uso en ambos idiomas **(bloqueado por OQ-005)**. | Obligación legal | inspección |

## 11. Reglas de negocio y flujos

### Reglas de negocio

| ID | Regla | Aplica a | Fuente |
| --- | --- | --- | --- |
| BR-001 | No se publican clientes, cifras, resultados ni testimonios inventados. | FR-003, FR-014, FR-035 | DESIGN.md |
| BR-002 | La acción principal se llama «Cuéntanos tu proyecto», o «Tell us about your project» en inglés, en la navegación, el hero, el formulario y la confirmación. | FR-002, FR-008, FR-023 | DESIGN.md |
| BR-003 | Los únicos datos oficiales son `yimall.co` y `hola@yimall.co`. | FR-009, FR-022 | DESIGN.md |
| BR-004 | Todo servicio pertenece a una de las tres líneas: software, contenido y video, o marketing. | FR-007, FR-010 | DESIGN.md |
| BR-005 | No se usan textos ni imágenes del marketplace. | Todo el portal | DESIGN.md |
| BR-006 | Los textos tratan al cliente de «tú» y evitan «soluciones integrales», «transformación digital», «360» y «ecosistema». | Textos en español | DESIGN.md |
| BR-007 | Un caso solo se publica con contenido real y autorización para mostrarlo. | FR-014 a FR-016 | Usuario; DESIGN.md |
| BR-008 | Una página solo se publica cuando está completa en ambos idiomas. | FR-029, FR-030, FR-033 | Usuario (dos idiomas) |
| BR-009 | El portal no guarda los datos del formulario en una base de datos propia. | FR-022 | Usuario |
| BR-013 | Un envío se considera automatizado si llena el campo trampa, si se completa en menos de 3 segundos o si supera los 5 envíos por hora desde la misma conexión. No se usan retos visibles. | FR-027 | Usuario |
| BR-014 | Los contactos que no terminan en contrato se eliminan del buzón a los 12 meses, sujeto a revisión legal. | FR-048 | Usuario |
| BR-012 | El portal no ofrece gestión de anuncios pagados. | FR-007, FR-011 | Usuario |
| BR-010 | Ningún sonido ni animación es el único medio para comunicar algo. | FR-055, FR-059 | WEB-ADR-011 |
| BR-011 | La elección hecha en el portal prevalece sobre la preferencia del sistema. | FR-043, FR-058 | WEB-ADR-011 |

### Flujo de contacto

```mermaid
flowchart TD
    A[Paso actual: una pregunta] --> B{¿Respuesta válida?}
    B -->|No| C[Explicar qué falta y conservar lo escrito]
    C --> A
    B -->|Sí| P{¿Es el paso 5?}
    P -->|No| N[Siguiente paso; las piezas se acercan]
    N --> A
    P -->|Sí| D{¿Envío automatizado?}
    D -->|Sí| E[Descartar]
    D -->|No| F{¿Correo aceptado?}
    F -->|Sí| G[Confirmar y registrar el evento]
    F -->|No| H[Informar y ofrecer WhatsApp y correo]
    H --> A
```

### Publicación de un caso

```mermaid
stateDiagram-v2
    [*] --> Borrador
    Borrador --> Publicado: contenido real, autorizado y completo en ambos idiomas
    Publicado --> Borrador: se retira la autorización
```

### Matriz CRUD

| Entidad | Cliente potencial / visitante | Buscador | Equipo de Yimall |
| --- | --- | --- | --- |
| Página, servicio o producto publicado | R | R | CRUD |
| Caso en borrador | — | — | CRUD |
| Contacto | C | — | R (en el buzón) |
| Métricas | — | — | R |

## 12. Datos

| Entidad | Campo | Tipo | Obligatorio | Validación | Notas |
| --- | --- | --- | --- | --- | --- |
| Contacto | Nombre | texto | Sí | De 1 a 100 caracteres | Dato personal |
| Contacto | Correo | correo | Sí | Formato de correo; hasta 254 caracteres | Dato personal |
| Contacto | Servicio de interés | opción | Sí | Una de las tres líneas de servicio o el lanzamiento completo | Puede venir preseleccionado |
| Contacto | Mensaje | texto | Sí | De 1 a 2.000 caracteres | Puede contener datos personales |
| Contacto | Empresa | texto | No | Hasta 100 caracteres | — |
| Contacto | Teléfono | texto | No | De 7 a 15 dígitos; admite + y espacios | Dato personal |
| Contacto | Autorización de datos | casilla | Sí | Marcada | Se incluye en el correo |
| Preferencias | Sonido, animaciones e intro vista | sí / no | No | — | Solo en el navegador; no identifican a la persona |

**Orden de los pasos:** (1) servicio de interés, (2) nombre, (3) mensaje, (4) correo y (5) revisión y autorización; empresa y teléfono se agregan en el paso 5.

- **Conservación y privacidad:** el portal no guarda el contacto (BR-009). En el buzón permanece hasta 12 meses si no hay contrato (BR-014).

## 13. Casos límite y manejo de errores

| Categoría | Caso | Comportamiento esperado | Requisito |
| --- | --- | --- | --- |
| Nulo / vacío | Falta un campo obligatorio | Señalar el campo y conservar lo escrito | FR-021 |
| Nulo / vacío | No hay casos o productos publicados | Ocultar la sección y sus enlaces | FR-015, FR-018 |
| Duplicados | Doble clic en enviar | Un solo correo | FR-025 |
| Concurrencia | N/A: no hay datos compartidos que se modifiquen | — | — |
| Permisos / visibilidad | Dirección de un caso en borrador | Página 404 | FR-016 |
| Límites | El mensaje supera los 2.000 caracteres | Explicar cuántos sobran, sin recortar el texto | FR-021 |
| Límites | Varias personas comparten conexión y superan el límite de envíos | Informar el fallo y ofrecer WhatsApp y correo | FR-024, FR-027 |
| Límites | Ventana de escritorio de 320 px de ancho | Contenido completo, sin desplazamiento horizontal | FR-042 |
| Límites | Dispositivo no identificado | Presentación móvil | FR-040 |
| Fallo externo | El proveedor de correo no responde | Avisar, conservar lo escrito y ofrecer otros canales | FR-024 |
| Límites | La persona cierra la página a mitad del formulario | Las respuestas se pierden: no se guardan datos personales en el navegador | BR-009 |
| Límites | La persona activó el sonido en otra visita, pero el navegador lo bloquea hasta la primera interacción | El portal queda en silencio hasta entonces | FR-059 |
| Fallo externo | La escena 3D no carga | Se conserva la imagen fija | FR-005, FR-045 |

## 14. Requisitos no funcionales

Los umbrales de NFR-001 a NFR-003 se miden en el percentil 75 de las visitas móviles.

| ID | Categoría | Requisito | Medida / umbral | Verificación |
| --- | --- | --- | --- | --- |
| NFR-001 | rendimiento | El portal deberá mostrar pronto su contenido principal. | LCP de 2,5 s o menos | análisis |
| NFR-002 | rendimiento | El portal deberá responder pronto a las interacciones. | INP de 200 ms o menos | análisis |
| NFR-003 | rendimiento | El portal deberá evitar saltos visuales. | CLS de 0,1 o menos | análisis |
| NFR-004 | rendimiento | Cada página publicada deberá superar la auditoría de Lighthouse en móvil. | 90 o más en rendimiento | prueba |
| NFR-005 | rendimiento | El portal deberá cargar de forma diferida las imágenes, los videos y la escena 3D que no formen parte del contenido principal, salvo la intro en la primera visita. | 0 solicitudes de esos recursos antes del LCP | prueba |
| NFR-006 | rendimiento | El navegador deberá reutilizar las imágenes ya descargadas. | 0 bytes de imagen transferidos al repetir una visita sin cambios | prueba |
| NFR-007 | accesibilidad | Los textos deberán contrastar con cualquier fondo sobre el que aparezcan. | 4,5:1 o más | prueba |
| NFR-008 | accesibilidad | Toda función deberá poder usarse con teclado y con foco visible. | 100 % de los elementos interactivos | prueba |
| NFR-009 | accesibilidad | El portal deberá cumplir las pautas WCAG 2.2. | Nivel AA | prueba |
| NFR-010 | privacidad | El portal no deberá escribir datos del formulario en registros ni en analítica. | 0 apariciones | inspección |
| NFR-011 | compatibilidad | El portal deberá funcionar en Chrome, Edge, Firefox y Safari, en computador y en móvil. | Últimas 2 versiones de cada uno | prueba |

## 15. Interfaces externas y recursos

| Interfaz / recurso | Propósito | Enlace / contrato |
| --- | --- | --- |
| Servicio de envío de correo | Entregar el formulario | [WEB-ADR-012](../../../adr/web/WEB-ADR-012-deliver-contact-form-through-an-email-service.md) |
| WhatsApp | Abrir una conversación | Número por definir (OQ-002) |
| Vercel | Hosting, imágenes y analítica | [WEB-ADR-008](../../../adr/web/WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md) |
| Google Search Console | Indexación y posiciones | https://search.google.com/search-console |
| Paquete web de marca | Favicon, íconos e imagen para redes | [docs/brand/web](../../../brand/web/README.md) |

## 16. Consideraciones de entrega

- **Migración:** N/A — no existe un sitio anterior documentado.
- **Lanzamiento:** se publica cuando estén resueltas las preguntas que bloquean el hero, el contacto y las páginas legales (OQ-002, OQ-003 y OQ-005). Los casos y productos se activan después.
- **Reversión:** se vuelve al despliegue anterior. No hay datos afectados.

## 17. Preguntas abiertas

| ID | Pregunta | Responsable | Bloquea | Estado |
| --- | --- | --- | --- | --- |
| OQ-001 | ¿Qué proveedor o servidor entregará el correo del formulario? | `briancastro-bc` | FR-022; US-007 | respondida (servicio de envío, WEB-ADR-012, 2026-12-31) |
| OQ-002 | ¿Cuál es el número oficial de WhatsApp y qué mensaje aparece escrito? | `briancastro-bc` | FR-028; US-008 | abierta |
| OQ-003 | ¿Qué tres piezas reales (software, video y marketing) se muestran en el hero? | dueño de la marca | FR-003; US-001 | abierta |
| OQ-004 | ¿Qué casos se publican, con qué datos y con qué autorización? | dueño de la marca | Publicar casos; no bloquea US-004 | abierta |
| OQ-005 | ¿Quién es el responsable legal del tratamiento de datos y quién redacta los textos legales? Debe revisarlos un abogado (en Colombia rige la Ley 1581 de 2012). | `briancastro-bc` | FR-048; US-013 | abierta |
| OQ-006 | ¿Qué longitudes máximas, formato de teléfono y criterio contra envíos automatizados se aplican? | `briancastro-bc` | FR-027, sección 12; US-006, US-007 | respondida (sección 12 y BR-013, 2026-12-31) |
| OQ-007 | ¿Qué nivel de accesibilidad se exige? Se sugiere WCAG 2.2 AA. | `briancastro-bc` | NFR-009; US-015 | respondida (WCAG 2.2 AA, 2026-12-31) |
| OQ-008 | ¿Se autoriza una versión 3D de las piezas del símbolo como ilustración? | dueño de la marca | Escena 3D de US-001 | respondida (autorizada, 2026-12-31) |
| OQ-009 | ¿Cuáles son las palabras clave prioritarias en cada idioma? | `briancastro-bc` | Metas de SEO y rutas; US-010 | abierta |
| OQ-010 | ¿Cuántos contactos por mes y qué posiciones se consideran un éxito, y en qué plazo? | `briancastro-bc` | Sección 3 | abierta |
| OQ-011 | ¿Cuáles son la línea de apertura y la acción principal en inglés? La marca solo aprobó las versiones en español. | dueño de la marca | US-001, US-009 | respondida (sección 9, 2026-12-31) |
| OQ-012 | ¿Qué navegadores y versiones mínimas se admiten? | `briancastro-bc` | NFR-011; US-011 | respondida (últimas 2 versiones de Chrome, Edge, Firefox y Safari, 2026-12-31) |
| OQ-013 | ¿Qué entregables concretos ofrece cada línea de servicio? | `briancastro-bc` | FR-007, FR-011; US-002 | respondida (sección 9, Oferta, 2026-12-31) |
| OQ-015 | ¿El sonido empieza activado o apagado? | `briancastro-bc` | FR-060; US-017 | respondida (apagado, 2026-12-31) |
| OQ-016 | ¿Se mide en qué paso se abandona el formulario? Permitiría saber si el *stepper* ayuda. | `briancastro-bc` | No bloquea; ampliaría FR-047 | abierta |
| OQ-017 | ¿Se escribe «Yimall» junto al elemento en las páginas internas? Quien llega desde un buscador no ve la intro, y el nombre completo solo está en el pie. | dueño de la marca | No bloquea; ampliaría FR-008 | abierta |
| OQ-014 | ¿Cuánto tiempo se conservan los contactos en el buzón? | `briancastro-bc` | Política de datos; US-013 | respondida (12 meses, BR-014; lo confirma un abogado, 2026-12-31) |
| OQ-018 | ¿Qué tiempo mínimo y qué límite de envíos por conexión se aplican? Se proponen 3 segundos y 5 envíos por hora. | `briancastro-bc` | BR-013; US-007 | respondida (3 segundos y 5 envíos por hora, 2026-12-31) |

## 18. Trazabilidad

### Requisitos → historias de usuario

| Requisito | Historias de usuario | Estado |
| --- | --- | --- |
| FR-001 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-002 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-003 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-004 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-005 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-006 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-007 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-008 | [US-003](user-stories/US-003-navigation-and-footer.md) | cubierto |
| FR-009 | [US-003](user-stories/US-003-navigation-and-footer.md) | cubierto |
| FR-062 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-010 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-011 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-012 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-013 | [US-002](user-stories/US-002-services.md) | cubierto |
| FR-014 | [US-004](user-stories/US-004-work-cases.md) | cubierto |
| FR-015 | [US-004](user-stories/US-004-work-cases.md) | cubierto |
| FR-016 | [US-004](user-stories/US-004-work-cases.md) | cubierto |
| FR-017 | [US-004](user-stories/US-004-work-cases.md) | cubierto |
| FR-018 | [US-005](user-stories/US-005-products.md) | cubierto |
| FR-019 | [US-005](user-stories/US-005-products.md) | cubierto |
| FR-020 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-021 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-022 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| FR-023 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| FR-024 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| FR-025 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| FR-026 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-027 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| FR-028 | [US-008](user-stories/US-008-whatsapp.md) | cubierto |
| FR-029 | [US-009](user-stories/US-009-languages.md) | cubierto |
| FR-030 | [US-009](user-stories/US-009-languages.md) | cubierto |
| FR-031 | [US-009](user-stories/US-009-languages.md) | cubierto |
| FR-065 | [US-009](user-stories/US-009-languages.md) | cubierto |
| FR-066 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| FR-067 | [US-009](user-stories/US-009-languages.md) | cubierto |
| FR-032 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-033 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-034 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-035 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-036 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-037 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-038 | [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| FR-039 | [US-011](user-stories/US-011-device-presentations.md) | cubierto |
| FR-040 | [US-011](user-stories/US-011-device-presentations.md) | cubierto |
| FR-041 | [US-011](user-stories/US-011-device-presentations.md) | cubierto |
| FR-042 | [US-011](user-stories/US-011-device-presentations.md) | cubierto |
| FR-043 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| FR-044 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| FR-063 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| FR-064 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-045 | [US-001](user-stories/US-001-hero.md) | cubierto |
| FR-046 | [US-014](user-stories/US-014-analytics.md) | cubierto |
| FR-047 | [US-014](user-stories/US-014-analytics.md) | cubierto |
| FR-048 | [US-013](user-stories/US-013-legal-pages.md) | cubierto |
| FR-049 | [US-016](user-stories/US-016-brand-intro.md) | cubierto |
| FR-050 | [US-016](user-stories/US-016-brand-intro.md) | cubierto |
| FR-051 | [US-016](user-stories/US-016-brand-intro.md) | cubierto |
| FR-052 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-053 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-054 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-055 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-056 | [US-006](user-stories/US-006-contact-form.md) | cubierto |
| FR-057 | [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| FR-058 | [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| FR-059 | [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| FR-060 | [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| FR-061 | [US-002](user-stories/US-002-services.md) | cubierto |
| NFR-001 | [US-012](user-stories/US-012-fast-loading.md), [US-016](user-stories/US-016-brand-intro.md) | cubierto |
| NFR-002 | [US-012](user-stories/US-012-fast-loading.md) | cubierto |
| NFR-003 | [US-012](user-stories/US-012-fast-loading.md) | cubierto |
| NFR-004 | [US-012](user-stories/US-012-fast-loading.md) | cubierto |
| NFR-005 | [US-012](user-stories/US-012-fast-loading.md) | cubierto |
| NFR-006 | [US-012](user-stories/US-012-fast-loading.md) | cubierto |
| NFR-007 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| NFR-008 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| NFR-009 | [US-015](user-stories/US-015-accessibility-preferences.md) | cubierto |
| NFR-010 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| NFR-011 | [US-011](user-stories/US-011-device-presentations.md) | cubierto |
| BR-001 | [US-001](user-stories/US-001-hero.md), [US-004](user-stories/US-004-work-cases.md), [US-010](user-stories/US-010-search-visibility.md) | cubierto |
| BR-002 | [US-001](user-stories/US-001-hero.md), [US-003](user-stories/US-003-navigation-and-footer.md), [US-006](user-stories/US-006-contact-form.md) | cubierto |
| BR-003 | [US-003](user-stories/US-003-navigation-and-footer.md), [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| BR-004 | [US-002](user-stories/US-002-services.md) | cubierto |
| BR-005 | [US-004](user-stories/US-004-work-cases.md), [US-005](user-stories/US-005-products.md) | cubierto |
| BR-006 | [US-002](user-stories/US-002-services.md) | cubierto |
| BR-007 | [US-004](user-stories/US-004-work-cases.md) | cubierto |
| BR-008 | [US-009](user-stories/US-009-languages.md) | cubierto |
| BR-009 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| BR-010 | [US-006](user-stories/US-006-contact-form.md), [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| BR-011 | [US-017](user-stories/US-017-sound-and-motion-controls.md) | cubierto |
| BR-012 | [US-002](user-stories/US-002-services.md) | cubierto |
| BR-013 | [US-007](user-stories/US-007-contact-delivery.md) | cubierto |
| BR-014 | [US-013](user-stories/US-013-legal-pages.md) | cubierto |

### Índice de propuestas

| ID | Título | Estado |
| --- | --- | --- |
| [PROP-001](proposals/PROP-001-blog.md) | Blog | propuesta |
| [PROP-002](proposals/PROP-002-contact-storage.md) | Guardar los contactos en una base de datos | propuesta |
| [PROP-003](proposals/PROP-003-product-pages.md) | Páginas propias de cada producto | propuesta |
| [PROP-004](proposals/PROP-004-google-analytics-4.md) | Google Analytics 4 | propuesta |
| [PROP-005](proposals/PROP-005-additional-languages.md) | Más idiomas | propuesta |

## 19. Historial de cambios

| Versión | Fecha | Cambio | Autor |
| --- | --- | --- | --- |
| 0.1.0 | 2026-12-31 | Borrador inicial | `briancastro-bc` |
| 0.2.0 | 2026-12-31 | Intro, formulario por pasos, sonido y controles de preferencias (FR-049 a FR-059, BR-010 y BR-011); cambian FR-004 y FR-043 | `briancastro-bc` |
| 0.2.1 | 2026-12-31 | El sonido empieza apagado (FR-060); se responde OQ-015 | `briancastro-bc` |
| 0.3.0 | 2026-12-31 | La intro muestra el logo completo y el elemento distintivo queda en la navegación (FR-008, FR-009, FR-045, FR-049 y NFR-005) | `briancastro-bc` |
| 1.0.0 | 2026-12-31 | Aprobación de la SPEC, las historias y las propuestas. Las preguntas abiertas siguen bloqueando las historias en `draft` | `briancastro-bc` |
| 1.1.0 | 2026-12-31 | Oferta de entrada y entregables (FR-061, BR-012), opción de lanzamiento en el formulario, WCAG 2.2 AA (NFR-009) y navegadores (NFR-011); se responden OQ-007, OQ-012 y OQ-013 | `briancastro-bc` |
| 1.2.0 | 2026-12-31 | Textos en inglés, límites de los campos, filtro antispam (BR-013), conservación (BR-014) y servicio de correo; se responden OQ-001, OQ-006, OQ-011 y OQ-014, y se abre OQ-018 | `briancastro-bc` |
| 1.3.0 | 2026-12-31 | Valores del filtro antispam (BR-013); se responde OQ-018 | `briancastro-bc` |
| 1.4.0 | 2026-12-31 | Lenguaje visual interactivo de WEB-ADR-013 (FR-062 a FR-064); cambian FR-002, FR-007, FR-043 y FR-044 | `briancastro-bc` |
| 1.4.1 | 2026-12-31 | Se responde OQ-008: se autoriza la versión 3D de las piezas en el hero | `briancastro-bc` |
| 1.5.0 | 2026-12-31 | Cabecera sin «Servicios» (FR-008), sugerencia descartable (FR-031), composición según el ancho (FR-039) e idioma recordado (FR-065) | `briancastro-bc` |
| 1.6.0 | 2026-12-31 | La intro se muestra solo en tableta y escritorio (FR-049 y FR-051, WEB-ADR-017) | `briancastro-bc` |
| 1.7.0 | 2026-12-31 | El cambio de idioma no recarga el documento (FR-030) | `briancastro-bc` |
| 1.8.0 | 2026-12-31 | Tema claro y oscuro (FR-066) y selector de idioma para más de dos idiomas (FR-067) | `briancastro-bc` |
