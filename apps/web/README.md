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
| `CONTACT_DELIVERY_FAKE` | Solo en local: `accept` o `fail` reemplaza al proveedor. Se ignora en producción | Se usa el proveedor |

## Estructura

| Ruta (`src/`) | Contenido |
| --- | --- |
| `proxy.ts` | Elige idioma y presentación y reescribe a la variante prerenderizada |
| `app/[locale]/[device]/` | Rutas finas: metadatos y carga de la presentación |
| `presentations/` | Composición de cada dispositivo: navegación y ubicación |
| `components/pages/`, `components/sections/` | Contenido de cada página, compartido entre presentaciones |
| `content/` | Única fuente de textos, rutas, casos y productos |
| `features/` | Contacto, intro, escena del hero, preferencias y analítica |

## Publicar contenido

- **Caso:** agrégalo en `src/content/cases.ts` con `published: true`, en ambos idiomas y con autorización (BR-007). La sección, los enlaces, la ruta y el mapa del sitio aparecen solos.
- **Producto:** agrégalo en `src/content/products.ts` cuando tenga nombre aprobado.

## Antes del lanzamiento

- Crear en Vercel Firewall la regla de 5 envíos por hora por conexión (BR-013). El límite en memoria es parcial: cada instancia cuenta aparte.
- Verificar el dominio `yimall.co` en el servicio de correo.
- Reemplazar las muestras del hero (OQ-003), publicar los textos legales (OQ-005) y configurar WhatsApp (OQ-002).
- Aprobar los textos en inglés (BR-008).
