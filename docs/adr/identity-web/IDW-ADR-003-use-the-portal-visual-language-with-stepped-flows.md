# IDW-ADR-003: Adoptar el lenguaje visual del portal con flujos paso a paso

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | [IDW-ADR-002](IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md) |
| Sustituido por | — |
| Relacionado | [WEB-ADR-013](../web/WEB-ADR-013-use-an-interactive-visual-language.md), [WEB-ADR-009](../web/WEB-ADR-009-ask-one-question-per-step-in-contact.md), [prototipo](../../assets/identity-web/mockups/README.md), [SPEC de identity-web](../../brain/identity-web/SPEC.md) |

## Contexto

[IDW-ADR-002](IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md) eligió una interfaz sobria y descartó el lenguaje interactivo del portal. Al ver los primeros mockups, el usuario pidió pantallas más modernas, con la línea visual del portal, registro e inicio de sesión paso a paso, y *glassmorphism*, *bento grid* y *liquid glass* donde apliquen. Aprobó la dirección del prototipo el 2027-01-01.

Lo que mostró la investigación (2027-01-01):

- [web.dev](https://web.dev/articles/sign-in-form-best-practices) recomienda un solo formulario si el correo y la contraseña se piden por separado. [Clerk](https://dashboard.clerk.com/sign-in) deja el campo de la contraseña oculto en el primer paso (medido).
- Apple reserva [Liquid Glass](https://developer.apple.com/design/human-interface-guidelines/materials) para controles y navegación, no para el contenido.
- El [W3C](https://www.w3.org/WAI/tutorials/forms/multi-page/) pide informar el avance y dejar revisar los pasos anteriores sin perder datos.

### Impulsores de la decisión

- Que la cuenta se reconozca como parte del mismo producto que el portal.
- Pedir una cosa a la vez.
- No aumentar el código que se ejecuta junto a las contraseñas.
- Legibilidad de los mensajes de estado, que exigen fondo claro.

## Opciones consideradas

### Opción 1: mantener la interfaz sobria de IDW-ADR-002

- Ventajas: menos superficies y estados que probar.
- Desventajas: no da el resultado pedido.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 2: el lenguaje del portal también detrás de los campos

- Ventajas: mayor impacto visual.
- Desventajas: los colores de error y éxito pierden contraste sobre el vidrio; contradice la guía de Apple.
- Resultado: descartada.

### Opción 3: el lenguaje del portal alrededor de una tarjeta blanca

- Ventajas: conserva la marca y la legibilidad; no necesita librerías nuevas.
- Desventajas: más trabajo de diseño y pruebas que la opción 1.
- Resultado: elegida (Usuario, 2027-01-01).

## Decisión

`identity-web` usará el **lenguaje visual del portal**, con los valores de `DESIGN.md`, y **flujos de un tema por paso** para entrar y para registrarse.

| Recurso | Dónde | Límite |
| --- | --- | --- |
| *Gradient mesh* y *grain* | Fondo de los pasos y celda principal de «Mi cuenta» | Quieto; una superficie visible por pantalla |
| *Glassmorphism* | Marco de los pasos y barra de «Mi cuenta» | Una por pantalla; nunca vidrio sobre vidrio |
| *Liquid glass* | Borde de esas dos piezas | Mejora opcional |
| *Bento grid* | «Mi cuenta» | Una celda principal y una acción por celda |
| Tarjeta blanca opaca | Todo campo, y lo que se lee antes de decidir | En los dos temas |
| Símbolo en tres piezas | Se acercan con cada paso y encajan al terminar | Sin movimiento con `prefers-reduced-motion` |

El movimiento se hace con **CSS**, sin librería de animación. Siguen fuera Three.js, la intro y el sonido.

Se mantienen de IDW-ADR-002 los **tokens de marca**, **shadcn/ui sobre Base UI con Tailwind CSS**, **react-hook-form y zod**, **TanStack Query** y **React Router**, y la regla sobre el paquete compartido.

## Consecuencias

### Positivas

- La cuenta y el portal se reconocen como uno.
- Ninguna dependencia nueva.

### Negativas / compromisos

- Entrar toma un paso más que con un formulario único.
- Cada superficie de vidrio necesita una versión opaca.

### Riesgos

- Un gestor de contraseñas puede no reconocer el formulario → **Mitigación**: correo y contraseña en un solo formulario; si los completa juntos, se salta el segundo paso.
- El registro se valida al final → **Mitigación**: un rechazo del motor lleva al paso del campo rechazado.
- El filtro del borde líquido usa una imagen que la CSP puede bloquear → **Mitigación**: se sirve como archivo del propio origen; si no carga, queda el vidrio normal.

## Cumplimiento

- Ningún campo ni mensaje de estado se muestra sobre vidrio.
- El texto sobre vidrio o *mesh* alcanza 4,5:1 sobre el punto más desfavorable. En el prototipo, el mínimo medido es 6,06:1.
- Las superficies son opacas con `prefers-reduced-transparency`, con `prefers-contrast: more` o sin soporte del navegador.
- El cambio de paso dura 240 ms y no bloquea la escritura.
- Ningún color, radio ni duración se escribe fuera de los tokens.
- Las dependencias de ejecución se limitan a las nombradas aquí y a React; añadir otra exige una ADR nueva.
- No se carga ningún recurso de terceros, salvo el logo de la aplicación en el consentimiento.
- Se verifica mediante revisión humana de cambios y las pruebas de US-002, US-007, US-014 y US-015.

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
| Ajustar «Account screens» en `DESIGN.md`, que hoy pide fondo blanco cálido y una sola tarjeta | `briancastro-bc` | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | Aceptación por `briancastro-bc` |
