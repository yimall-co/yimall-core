# Prototipo de identity-web

| Campo | Valor |
| --- | --- |
| Estado | Versión 2, dirección aprobada el 2027-01-01 (OQ-004), con la corrección de la fecha de nacimiento |
| Fecha | 2027-01-01 |
| Relacionado | [SPEC](../../../brain/identity-web/SPEC.md), [IDW-ADR-002](../../../adr/identity-web/IDW-ADR-002-compose-a-sober-ui-with-few-dependencies.md), [WEB-ADR-013](../../../adr/web/WEB-ADR-013-use-an-interactive-visual-language.md), [DESIGN.md](../../../brand/DESIGN.md) |

Muestra la dirección visual y los pasos. No es código de la aplicación y no envía ni guarda nada.

## Cómo verlo

Abre [`index.html`](index.html) en un navegador. La barra negra de abajo cambia de pantalla y de tema; no es parte del diseño. Necesita el submódulo `docs/brand`.

| Pantalla | Qué probar | Historias |
| --- | --- | --- |
| Entrar | Correo, contraseña y código. La contraseña `mal` y el código `000000` muestran los errores | US-002, US-004 |
| Crear cuenta | Cinco pasos, volver, editar desde la revisión y verificar el correo | US-007 |
| Permiso | Consentimiento | US-009 |
| Mi cuenta | Bento y sus diálogos | US-010 a US-013 |

## Decisiones visuales

| Recurso | Dónde | Por qué |
| --- | --- | --- |
| *Gradient mesh* y *grain* | Fondo de los pasos y celda principal de «Mi cuenta» | Es el fondo del portal |
| *Glassmorphism* | Marco de los pasos y barra de «Mi cuenta» | Hay algo detrás que se ve a través. Nunca vidrio sobre vidrio |
| *Liquid glass* | Solo el borde de esas dos piezas, en navegadores con Chromium | El diseño está completo sin él |
| *Bento grid* | «Mi cuenta» | Es la única pantalla con cinco temas distintos |
| Tarjeta blanca opaca | Todo lo que se escribe o se lee antes de decidir | Los colores de error exigen fondo claro |
| Símbolo que se arma | Una pieza se acerca con cada paso y encaja al terminar | La convergencia del formulario de contacto del portal |
