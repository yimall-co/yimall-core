# identity-web

Interfaz de la cuenta Yimall: inicio de sesión, consentimiento y «Mi cuenta». Solo presenta: las reglas, las sesiones y los tokens son del [`identity-provider`](../identity-provider/README.md).

- [SPEC e historias](../../docs/brain/identity-web/SPEC.md)
- [ADR-006](../../docs/adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) y [ADR de `identity-web`](../../docs/adr/identity-web/README.md)

**Estado:** todas las pantallas del MVP están implementadas y el motor ya no tiene las suyas (FR-065).

## Comandos

| Comando | Uso |
| --- | --- |
| `pnpm install` | Instalar dependencias |
| `pnpm test` | Pruebas unitarias |
| `pnpm build` | Comprobar tipos y generar `dist/` |
| `pnpm e2e` | Compilar y recorrer las pantallas en Chrome con la CSP de producción y un motor simulado |
| `pnpm exec playwright test full-stack --project=chrome` | Recorrido completo contra el motor real; las variables están en `e2e/full-stack.spec.ts` |
| `node tests/gateway.check.mjs <puerto> [render]` | Comprobar el gateway local, o el de Render, contra un motor simulado |

## Publicación local

`docker compose up -d --build --wait` publica todo en `https://localhost:8443`: Caddy entrega las pantallas (`/signin/*`, `/consent/requests/*` y `/account/*`, salvo `/account/callback`) y envía lo demás al motor.

Para recorrerlo a mano, con una aplicación que pide permiso, ver [«Probar OpenID Connect y OAuth 2.0 completos»](../identity-provider/README.md#probar-openid-connect-y-oauth-20-completos).

Si `localhost` no está en tu certificado de desarrollo, indica uno de sus nombres en `IDP_CERT_NAME`.

## Publicación en Render

La misma imagen, `docker build -f apps/identity-web/Dockerfile .` desde la raíz, arranca por defecto con `docker/caddy/render.caddy`. Los pasos están en [«Despliegue»](../identity-provider/README.md#despliegue) del motor.

## Textos e idiomas

Los componentes no tienen textos propios: los piden por su clave con `react-i18next` ([IDW-ADR-004](../../docs/adr/identity-web/IDW-ADR-004-translate-with-i18next-and-json-templates.md)). TypeScript rechaza una clave que no existe.

| Plantilla | Textos |
| --- | --- |
| `common.json` | Acciones, campos, errores y reglas que comparten las pantallas |
| `signin.json` | Entrar, registrarse, recuperar la contraseña y cerrar sesión |
| `consent.json` | Consentimiento |
| `account.json` | «Mi cuenta» |

Una variable se escribe `{{email}}`; un enlace dentro de un texto, `<terms>términos</terms>` con el componente `Trans`; un plural, con los sufijos `_one` y `_other`.

Para agregar un idioma:

1. Copia `src/locales/es` a `src/locales/<idioma>` y traduce los valores, no las claves.
2. Regístralo en `src/i18n/index.ts` (`resources` y `REGIONS`), `account.ts` y `consent.ts`. TypeScript marca lo que falte.
3. Ejecuta `pnpm test`: comprueba que no falten claves ni variables. Mide el peso con `pnpm build` (NFR-004).

Por ahora solo se muestra el español (BR-005). Qué decide el idioma de cada persona está abierto en [PROP-001](../../docs/brain/identity-web/proposals/PROP-001-additional-languages.md).

## Estructura

| Carpeta | Contenido |
| --- | --- |
| `src/locales` | Textos, en plantillas JSON de i18next: una carpeta por idioma |
| `src/i18n` | Configuración de i18next, fechas y horas |
| `src/lib` | Cliente de la API, pasos del motor, formularios por paso y reglas que solo ayudan a escribir |
| `src/ui` | Materiales, escenario de los pasos, campos y mensajes de error |
| `src/signin`, `src/consent`, `src/account` | Un flujo por carpeta |
| `e2e` | Pruebas por historia, con las etiquetas de los requisitos |

La CSP vive en `docker/caddy/identity.caddy`; las pruebas la leen de ahí.
