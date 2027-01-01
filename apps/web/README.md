# `web` · portal público de Yimall

Implementa la [SPEC de landing](../../docs/brain/web/landing/SPEC.md) según las [ADR de `web`](../../docs/adr/web/README.md) y [`DESIGN.md`](../../docs/brand/DESIGN.md).

## Comandos

```sh
pnpm install
pnpm dev          # http://localhost:3000
pnpm typecheck && pnpm lint && pnpm test
pnpm build && pnpm e2e   # la primera vez: pnpm exec playwright install chromium
```

## Variables de entorno

Créalas en `.env.local` (ignorado por Git) o en Vercel. Ninguna es obligatoria para desarrollar.

| Variable | Uso | Si falta |
| --- | --- | --- |
| `RESEND_API_KEY` | Clave del servicio de correo (WEB-ADR-012). Secreto | El formulario informa que no se envió |
| `RESEND_FROM` | Remitente en un dominio verificado, p. ej. `Yimall <web@yimall.co>` | Igual que la anterior |
| `NEXT_PUBLIC_WHATSAPP_NUMBER` | Número oficial, solo dígitos con indicativo (OQ-002) | No se muestra ningún enlace de WhatsApp |
| `BETTER_I18N_PROJECT` | `organización/proyecto` de better-i18n | Se usan `messages/es.json` y `messages/en.json` |
| `CONTACT_DELIVERY_FAKE` | Solo en local: `accept` o `fail` reemplaza al proveedor. Se ignora en producción | Se usa el proveedor |

## Estructura

Sigue la de [`ym-landing`](https://github.com/yimall-co/ym-landing/tree/dev/apps/web). Los alias (`features/*`, `layouts/*`, `lib/*`, …) están en `tsconfig.json`.

| Ruta | Contenido |
| --- | --- |
| `messages/` | Textos en español e inglés |
| `src/proxy.ts` | Elige idioma y presentación y reescribe a la variante prerenderizada |
| `src/app/[locale]/[device]/(marketing)/` | Rutas finas: metadatos y página |
| `src/components/pages/` | Una carpeta por página; `mobile`, `tablet` y `desktop` donde la composición cambia |
| `src/components/layouts/` | Base (proveedores), cabecera, pie y marco público |
| `src/components/features/` | Contacto (`actions`, `hooks`, `schema`), hero, servicios, intro, idioma y preferencias |
| `src/components/ui/` | Primitivas compartidas |
| `src/shared/` | Contexto de dispositivo y *hooks* |
| `src/lib/`, `src/env/` | i18n, rutas, contenido y variables de entorno |

## Agregar un idioma

1. Súmalo a `LOCALES` y `LANGUAGE_NAMES` en `src/lib/i18n/constants.ts`.
2. Crea `messages/<código>.json` (la sugerencia se escribe en ese idioma) y regístralo en `src/lib/i18n/messages.ts`.
3. Completa sus rutas en `src/lib/i18n/routes.ts`: TypeScript señala las que falten.

El menú, el pie, la sugerencia, el mapa del sitio y `hreflang` salen de esa lista.

## Temas

Las superficies y el texto usan `canvas`, `ink`, `ink-muted` y `card` (`globals.css`). Los colores de marca (`primary`, `neutral`, …) no cambian con el tema.

## Publicar contenido

- **Caso:** agrégalo en `src/lib/content/cases.ts` con `published: true`, en ambos idiomas y con autorización (BR-007).
- **Producto:** agrégalo en `src/lib/content/products.ts` cuando tenga nombre aprobado.

## Antes del lanzamiento

- Crear en Vercel Firewall la regla de 5 envíos por hora por conexión (BR-013). El límite en memoria es parcial: cada instancia cuenta aparte.
- Verificar el dominio `yimall.co` en el servicio de correo.
- Reemplazar las muestras del hero (OQ-003), publicar los textos legales (OQ-005) y configurar WhatsApp (OQ-002).
- Aprobar los textos en inglés (BR-008).
