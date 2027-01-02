# Identity Web

| Campo | Valor |
| --- | --- |
| **Estado:** | Implementada en `apps/identity-web`; FR-074 y FR-075 pendientes de aprobación |
| **Versión:** | 1.4.0 |
| **Responsable:** | `briancastro-bc` |

Interfaz de la cuenta Yimall: inicio de sesión, registro, recuperación, consentimiento y «Mi cuenta». Solo presenta pantallas: las reglas, las sesiones y los tokens son del [`identity-provider`](../identity-provider/README.md). Su código está en `apps/identity-web`.

## Por dónde empezar

| Necesito... | Ir a |
| --- | --- |
| Saber qué hace la interfaz y qué falta decidir | [SPEC](SPEC.md) |
| Implementar o probar un comportamiento | [Historias de usuario](user-stories/) |
| Ver qué quedó fuera del MVP | [Propuestas](proposals/) |
| Conocer las decisiones técnicas | [ADR de `identity-web`](../../adr/identity-web/README.md) y [ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) |
| Conocer las reglas de identidad | [Contextos del `identity-provider`](../identity-provider/README.md#contextos-delimitados-bounded-contexts) |

## Stack

| Componente | Valor | Fuente |
| --- | --- | --- |
| Interfaz | React, TypeScript y Vite, como archivos estáticos | [IDW-ADR-001](../../adr/identity-web/IDW-ADR-001-use-react-with-vite-as-static-files.md) |
| Componentes | shadcn/ui sobre Base UI y Tailwind CSS, con el lenguaje visual del portal | [IDW-ADR-003](../../adr/identity-web/IDW-ADR-003-use-the-portal-visual-language-with-stepped-flows.md) |
| Publicación | Caddy, en el mismo origen que el `identity-provider` | [ADR-006](../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) |

Estas ADR están aceptadas desde el 2027-01-01.
