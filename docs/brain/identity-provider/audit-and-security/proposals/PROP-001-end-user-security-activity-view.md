# PROP-001 — Vista del usuario final de su actividad y alertas de seguridad

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-006, FR-017 |
| Historias relacionadas | [US-002](../user-stories/US-002-unified-admin-query.md), [US-006](../user-stories/US-006-alert-admin-query.md) |

## Resumen

Permitir que el usuario final vea, desde las páginas de cuenta, su actividad de seguridad reciente (inicios de sesión, cambios de credenciales, revocaciones) y las alertas que afectan a su cuenta.

## Problema u oportunidad

En el MVP solo el administrador consulta la copia central y las alertas. El usuario final no puede comprobar por sí mismo si alguien intentó entrar en su cuenta o si hubo actividad que no reconoce.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando un usuario final con un access token activo pida su actividad de seguridad, el servicio de seguridad deberá devolver los eventos de la copia central de su propio `sub`.
- (candidata) Cuando un usuario final pida sus alertas, el servicio de seguridad deberá devolver las alertas cuyo sujeto sea su `sub`.

## Dependencias con el MVP

- Copia central (FR-001 a FR-005) y consulta unificada (FR-006, [US-002](../user-stories/US-002-unified-admin-query.md)); alertas (FR-017, [US-006](../user-stories/US-006-alert-admin-query.md)).
- Las páginas de cuenta son de `identity-and-accounts` (BR-018 de ese contexto).

## Impacto y riesgos

- Exponer IP o datos de otros contextos al usuario exige revisar qué campos son apropiados (privacidad).
- Requiere un diseño de pantalla en las páginas de cuenta.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué tipos de evento y qué campos ve el usuario?
- ¿Ve también las alertas "una IP, muchas cuentas" que incluyen fallos contra su cuenta?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Diseño de la sección en las páginas de cuenta acordado con `identity-and-accounts`.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
