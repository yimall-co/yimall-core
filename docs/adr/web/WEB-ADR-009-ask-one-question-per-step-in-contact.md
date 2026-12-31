# WEB-ADR-009: Pedir los datos de contacto con un stepper, una pregunta por paso

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (US-006) |

## Contexto

El formulario es el objetivo principal del portal. Mostrar siete campos a la vez se siente como un trámite. El usuario pidió un *stepper* que entretenga, pida un dato por paso y motive a continuar.

Lo que muestra la investigación (2026-12-31):

- [Don't Board Me](https://dontboardme.com/book-now) hace una pregunta por pantalla, con «1-6», barra de avance y «Next» desactivado hasta responder. Al avanzar pierde el foco del teclado (medido).
- El sistema de diseño de [GOV.UK](https://design-system.service.gov.uk/patterns/question-pages/) recomienda una pregunta por página, pero su [investigación](https://designnotes.blog.gov.uk/2015/07/03/one-thing-per-page/) no encontró que los indicadores de avance mejoren la finalización.
- El [W3C](https://www.w3.org/WAI/tutorials/forms/multi-page/) pide informar cuántos pasos hay y en cuál está la persona.

### Impulsores de la decisión

- Que responder se sienta ligero, en especial en el teléfono.
- Pedir primero lo fácil y dejar los datos personales para después.
- Que funcione con teclado, lector de pantalla y sin JavaScript.
- No perder lo que la persona ya escribió.

## Opciones consideradas

### Opción 1: un solo formulario con todos los campos (versión anterior)

- Ventajas: se ve todo de una vez; menos clics.
- Desventajas: muestra todo de golpe, justo lo que el usuario quiere evitar.
- Resultado: descartada por el usuario.

### Opción 2: un paso por cada campo, incluidos los opcionales

- Ventajas: coherencia estricta: siempre un dato.
- Desventajas: siete pasos, dos de ellos para datos que no son necesarios.
- Resultado: descartada porque alarga el recorrido sin aportar.

### Opción 3: cinco pasos con una sola pregunta obligatoria en cada uno

- Ventajas: corto, y el último sirve para revisar.
- Desventajas: más clics que un formulario único.
- Resultado: elegida.

## Decisión

El formulario tendrá **cinco pasos con una pregunta obligatoria cada uno**: (1) qué quiere hacer, (2) nombre, (3) idea, (4) correo y (5) revisión con la autorización de datos. Empresa y teléfono son opcionales y se agregan en el último paso.

La motivación viene de la marca: con cada respuesta, las tres piezas del símbolo se acercan, y encajan al enviar. El nombre de la persona aparece en las preguntas siguientes. No se usan puntos, premios ni cuentas regresivas.

## Consecuencias

### Positivas

- La primera respuesta es un toque y no pide datos personales.
- Los errores aparecen de uno en uno, junto a su pregunta.
- El avance cuenta la idea de marca sin texto adicional.

### Negativas / compromisos

- Más clics para quien ya sabe qué escribir.
- Más estados que diseñar y probar que en un formulario simple.

### Riesgos

- Más pasos pueden reducir los envíos → **Mitigación**: se decide con datos si se mide el abandono por paso (OQ-016 de la SPEC).
- Cerrar la página borra las respuestas → **Mitigación**: ninguna por ahora; guardarlas en el navegador dejaría datos personales en equipos compartidos.

## Cumplimiento

- Cada paso tiene una sola pregunta obligatoria y muestra «Paso N de 5» como texto.
- «Siguiente» nunca aparece desactivado: si falta el dato, explica qué falta.
- Al cambiar de paso, el foco pasa a la nueva pregunta; al cargar la página, el foco no se mueve.
- Volver atrás o editar conserva todas las respuestas.
- Las respuestas viven solo en memoria hasta el envío; no se guardan en el navegador.
- Sin JavaScript, el HTML ofrece todos los campos en un solo formulario.
- La altura de la tarjeta no cambia entre los pasos 1 a 4.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Decidir si se mide el abandono por paso (OQ-016 de la SPEC) | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
