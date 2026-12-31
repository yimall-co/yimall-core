# Web

| Campo | Valor |
| --- | --- |
| **Estado:** | Implementado en [`apps/web`](../../../apps/web/README.md); sin publicar |
| **Versión:** | 1.0.0 |
| **Responsable:** | `briancastro-bc` |

Portal público de Yimall en `yimall.co`. Es el punto de partida de las ventas y también el portafolio de la empresa. Su código vive en [`apps/web`](../../../apps/web/README.md).

## Por dónde empezar

| Necesito... | Ir a |
| --- | --- |
| Saber qué hace el portal y qué falta decidir | [SPEC de landing](landing/SPEC.md) |
| Implementar o probar un comportamiento | [Historias de usuario](landing/user-stories/) |
| Conocer las decisiones técnicas | [ADR de `web`](../../adr/web/README.md) |
| Ver cómo se verán las pantallas | [Mockups](../../assets/web/mockups/README.md) |
| Aplicar la marca | [DESIGN.md](../../brand/DESIGN.md) |

## Stack

| Componente | Valor | Fuente |
| --- | --- | --- |
| Framework | Next.js con App Router, última versión estable | [WEB-ADR-001](../../adr/web/WEB-ADR-001-use-nextjs-app-router.md) |
| Interfaz | shadcn/ui sobre Base UI, Tailwind CSS y React Bits | [WEB-ADR-005](../../adr/web/WEB-ADR-005-compose-ui-with-shadcn-base-ui-and-react-bits.md) |
| 3D | Three.js con React Three Fiber, solo en la intro y el hero | [WEB-ADR-007](../../adr/web/WEB-ADR-007-limit-threejs-to-a-progressive-hero.md) |
| Hosting y analítica | Vercel, sin cookies de seguimiento | [WEB-ADR-008](../../adr/web/WEB-ADR-008-host-on-vercel-with-cookieless-analytics.md) |
| Correo del formulario | Servicio de envío, con Resend como primera opción | [WEB-ADR-012](../../adr/web/WEB-ADR-012-deliver-contact-form-through-an-email-service.md) |

Todas estas ADR están aceptadas desde el 2026-12-31.

## Contextos

| Contexto | Descripción | Fuente |
| --- | --- | --- |
| **Landing** | Inicio, servicios, casos, productos, contacto y páginas legales | [`./landing`](landing/SPEC.md) |
