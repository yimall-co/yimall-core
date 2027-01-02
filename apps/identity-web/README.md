# identity-web

Interfaz de la cuenta Yimall: inicio de sesión, consentimiento y «Mi cuenta». Solo presenta: las reglas, las sesiones y los tokens son del [`identity-provider`](../identity-provider/README.md).

- [SPEC e historias](../../docs/brain/identity-web/SPEC.md)
- [ADR-006](../../docs/adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) y [ADR de `identity-web`](../../docs/adr/identity-web/README.md)

**Estado:** todas las pantallas del MVP están implementadas. El motor conserva las suyas hasta que se apruebe su retiro (FR-065).

## Comandos

| Comando | Uso |
| --- | --- |
| `pnpm install` | Instalar dependencias |
| `pnpm test` | Pruebas unitarias |
| `pnpm build` | Comprobar tipos y generar `dist/` |
| `pnpm e2e` | Compilar y recorrer las pantallas en Chrome con la CSP de producción y un motor simulado |
| `pnpm exec playwright test full-stack --project=chrome` | Recorrido completo contra el motor real; las variables están en `e2e/full-stack.spec.ts` |
| `node tests/gateway.check.mjs <puerto> <web\|engine>` | Comprobar `docker/caddy/Caddyfile` contra un motor simulado |

## Publicación local

`docker compose up -d --build --wait` publica todo en `https://localhost:8443`. Caddy reparte las rutas y cada grupo de pantallas se mueve por separado (FR-064):

| Variable | Rutas | Valores |
| --- | --- | --- |
| `IDW_SIGNIN` | `/signin/*` | `engine` (por defecto) o `web` |
| `IDW_CONSENT` | `/consent/requests/*` | igual |
| `IDW_ACCOUNT` | `/account/*`, salvo `/account/callback` | igual |

Si `localhost` no está en tu certificado de desarrollo, indica uno de sus nombres en `IDP_CERT_NAME`.

## Estructura

| Carpeta | Contenido |
| --- | --- |
| `src/lib` | Cliente de la API, pasos del motor, formularios por paso y reglas que solo ayudan a escribir |
| `src/ui` | Materiales, escenario de los pasos, campos y mensajes de error |
| `src/signin`, `src/consent`, `src/account` | Un flujo por carpeta |
| `e2e` | Pruebas por historia, con las etiquetas de los requisitos |

La CSP vive en `docker/caddy/Caddyfile`; las pruebas la leen de ahí.
