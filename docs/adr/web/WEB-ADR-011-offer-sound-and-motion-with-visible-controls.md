# WEB-ADR-011: Ofrecer sonido y movimiento con controles visibles

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-31 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Prevalece sobre | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md), [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md), [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md), [SPEC de landing](../../brain/web/landing/SPEC.md) (US-017) |

## Contexto

El usuario pidió sonidos y animaciones, y que ambos se puedan desactivar. La marca no define sonido. Los navegadores [no permiten reproducir audio](https://developer.chrome.com/blog/web-audio-autoplay) antes de la primera interacción, así que la intro automática sería silenciosa aunque el sonido estuviera activado. [Adam Perlis](https://adamperlis.com/) resuelve el control con un interruptor «Sound On/Off» siempre a la vista.

### Impulsores de la decisión

- El sonido debe confirmar una acción, no ambientar.
- Control inmediato, sin buscar en un menú.
- No sumar peso a la carga.
- Pautas [1.4.2](https://www.w3.org/WAI/WCAG22/Understanding/audio-control.html) y [2.3.3](https://www.w3.org/WAI/WCAG22/Understanding/animation-from-interactions.html) de WCAG 2.2.

## Opciones consideradas

### Opción 1: sin sonido, y con la preferencia de movimiento del sistema

- Ventajas: lo más sobrio.
- Desventajas: no cumple lo pedido.
- Resultado: descartada por el usuario.

### Opción 2: música o sonido ambiente

- Ventajas: más inmersivo.
- Desventajas: interrumpe, pesa y exige un control de pausa.
- Resultado: descartada porque distrae del objetivo de contacto.

### Opción 3: archivos de audio cortos

- Ventajas: timbre más rico.
- Desventajas: descargas y licencias que gestionar.
- Resultado: descartada en el MVP por su peso; se puede retomar si se crea una identidad sonora.

### Opción 4: sonidos cortos generados con Web Audio

- Ventajas: sin descargas y con el mismo momento que el movimiento.
- Desventajas: timbre más simple.
- Resultado: elegida.

## Decisión

El portal tendrá **sonidos cortos generados en el navegador** y **dos controles visibles, Sonido y Animaciones**, en la navegación de todas las páginas. En móvil están en la cabecera y, con texto, en el menú.

- Hay tres notas, una por pieza del símbolo. Suenan al encajar una pieza, avanzar o volver en el formulario, cometer un error, enviar y activar el sonido.
- El sonido empieza **apagado** y solo se oye si la persona lo activa. Muchas visitas ocurren en oficinas o lugares compartidos, donde un sonido inesperado puede hacer que cierren la página.
- Las animaciones empiezan según la preferencia del sistema.
- La elección de la persona se guarda en su navegador y prevalece sobre la del sistema.

## Consecuencias

### Positivas

- Cada sonido coincide con algo que la persona hizo.
- El portal no descarga archivos de audio.
- Nadie oye un sonido que no pidió, y la quietud está a un toque.

### Negativas / compromisos

- Dos controles más en una navegación compacta.
- Muchas personas no descubrirán los sonidos.
- Hay que probar cada animación también en su estado final.

### Riesgos

- El sonido activado molesta en una visita posterior, en un lugar silencioso → **Mitigación**: volumen bajo, duración corta y control a la vista.
- El símbolo de las animaciones no es universal → **Mitigación**: nombre accesible, texto de ayuda y etiqueta escrita en el menú móvil.

## Cumplimiento

- El sonido está apagado hasta que la persona lo activa en el portal.
- Ningún sonido se reproduce sin una acción de la persona ni dura más de 0,5 segundos.
- No hay música ni sonido continuo.
- Todo lo que comunica un sonido o una animación también se comunica con texto o forma.
- Los controles tienen nombre accesible, estado y un área de 44 px o más.
- Desactivar las animaciones surte efecto de inmediato, incluso durante la intro.
- En el navegador solo se guardan las preferencias y si ya se vio la intro; nunca datos personales.
- Se verifica mediante revisión humana de cambios y PRs.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.5 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |
| Confirmar las tres notas como sonido de Yimall antes de publicarlas | dueño de la marca | abierto |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-31 | Propuesta inicial |
| 0.2 | 2026-12-31 | El sonido empieza apagado, por decisión de `briancastro-bc` |
| 0.3 | 2026-12-31 | En móvil, los controles pasan al menú |
| 0.4 | 2026-12-31 | Los controles vuelven a la cabecera móvil: el elemento ocupa menos que el logo |
| 0.5 | 2026-12-31 | Aceptación por `briancastro-bc`; las preguntas abiertas pasan a puntos de acción |
