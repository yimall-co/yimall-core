# PROP-008 — Otros formatos de sujeto de la RFC 9493

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-014, FR-050 |
| Historias relacionadas | [US-014](../user-stories/US-014-set-format-and-session-revoked.md) |

## Resumen

Admitir otros formatos de identificador de sujeto de la RFC 9493 además de `iss_sub`, por ejemplo `email`.

## Problema u oportunidad

El MVP solo usa `iss_sub` (BR-014). Algunos receptores identifican a sus usuarios por correo y tendrían que traducir el `sub`.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Donde el cliente pida el formato `email` en su stream, el servicio de seguridad deberá identificar al usuario de cada SET con su correo verificado.

## Dependencias con el MVP

- Formato del SET (FR-049, FR-050) y configuración del stream (FR-038, FR-041).

## Impacto y riesgos

- Enviar el correo amplía los datos personales compartidos; debe cuadrar con el consentimiento de `consent-and-grants`.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué formatos? ¿Solo para clientes con el scope `email` concedido?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Revisión de privacidad aprobada por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
