# Registros de Decisiones de Arquitectura (ADR) — `web`

Registro de las decisiones arquitectónicas propias del portal ***web***. Prefijo de ID: `WEB` (`WEB-ADR-NNN`).

El portal ***web*** hereda todas las [ADR globales](../README.md) vigentes. Una ADR de esta carpeta solo prevalece sobre una global cuando está `Aceptada` y lo declara en su campo `Prevalece sobre` (ver [Jerarquía](../README.md#jerarquía)).

| ID | Título | Estado | Fecha | Prevalece sobre | Sustituido por |
| --- | --- | --- | --- | --- | --- |
| [WEB-ADR-001](WEB-ADR-001-use-nextjs-app-router.md) | Adoptar Next.js con App Router para el portal web | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-002](WEB-ADR-002-serve-adaptive-presentations-by-device.md) | Servir presentaciones adaptativas por tipo de dispositivo | Sustituido por WEB-ADR-014 | 2026-12-31 | — | [WEB-ADR-014](WEB-ADR-014-adapt-composition-to-viewport-width.md) |
| [WEB-ADR-003](WEB-ADR-003-design-urls-and-content-for-search.md) | Diseñar URL, contenido y metadatos para los buscadores | Sustituido por WEB-ADR-015 | 2026-12-31 | — | [WEB-ADR-015](WEB-ADR-015-translate-with-better-i18n-and-remember-language.md) |
| [WEB-ADR-004](WEB-ADR-004-prerender-pages-and-defer-heavy-resources.md) | Prerenderizar las páginas y diferir los recursos pesados | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-005](WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md) | Componer la interfaz con shadcn/ui sobre Base UI y React Bits | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-006](WEB-ADR-006-define-visual-and-interaction-language.md) | Definir el lenguaje visual y de interacción del portal | Sustituido por WEB-ADR-013 | 2026-12-31 | — | [WEB-ADR-013](WEB-ADR-013-use-an-interactive-visual-language.md) |
| [WEB-ADR-007](WEB-ADR-007-limit-threejs-to-a-progressive-hero.md) | Limitar Three.js a la intro y al hero, con mejora progresiva | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-008](WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md) | Alojar el portal en Vercel con analítica sin cookies | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-009](WEB-ADR-009-ask-one-question-per-step-in-contact.md) | Pedir los datos de contacto con un stepper, una pregunta por paso | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-010](WEB-ADR-010-open-with-a-skippable-brand-intro.md) | Abrir el inicio con una intro de marca breve que se puede saltar | Sustituido por WEB-ADR-017 | 2026-12-31 | — | [WEB-ADR-017](WEB-ADR-017-play-the-brand-intro-on-tablet-and-desktop-only.md) |
| [WEB-ADR-011](WEB-ADR-011-offer-sound-and-motion-with-visible-controls.md) | Ofrecer sonido y movimiento con controles visibles | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-012](WEB-ADR-012-deliver-contact-form-through-an-email-service.md) | Entregar el formulario de contacto con un servicio de envío de correo | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-013](WEB-ADR-013-use-an-interactive-visual-language.md) | Adoptar un lenguaje visual interactivo con materiales y bento | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-014](WEB-ADR-014-adapt-composition-to-viewport-width.md) | Adaptar la composición al ancho de la ventana después de hidratar | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-015](WEB-ADR-015-translate-with-better-i18n-and-remember-language.md) | Traducir con next-intl y better-i18n, y recordar el idioma elegido | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-016](WEB-ADR-016-adopt-client-libraries-for-forms-data-and-motion.md) | Adoptar react-hook-form, zod, TanStack Query y motion en el portal | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-017](WEB-ADR-017-play-the-brand-intro-on-tablet-and-desktop-only.md) | Mostrar la intro de marca solo en tableta y escritorio | Aceptado | 2026-12-31 | — | — |
| [WEB-ADR-018](WEB-ADR-018-offer-light-and-dark-themes-and-a-scalable-language-picker.md) | Ofrecer tema claro y oscuro, y un selector de idioma que escale | Aceptado | 2026-12-31 | — | — |

## Estados

Los mismos del [índice global](../README.md#estados): `Propuesto`, `Aceptado`, `Rechazado` y `Sustituido por WEB-ADR-xxx`.
