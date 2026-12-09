# PROP-003 — Alertas por correo a administradores

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-018, BR-007 |
| Historias relacionadas | [US-007](../user-stories/US-007-alert-webhook.md) |

## Resumen

Enviar cada alerta por correo a los administradores, además de la API y el webhook.

## Problema u oportunidad

En el MVP las alertas solo llegan por la API y por el webhook que configure el operador (BR-007). Si no hay webhook o nadie lo vigila, una alerta puede pasar inadvertida.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando se cree una alerta, el servicio de seguridad deberá enviar un correo con su tipo, sujeto e instante a las cuentas con rol `admin`.

## Dependencias con el MVP

- Alertas (FR-009 a FR-017) y webhook (FR-018 a FR-022, [US-007](../user-stories/US-007-alert-webhook.md)); esta propuesta no cambia su comportamiento.

## Impacto y riesgos

- Requiere un canal de correo, que hoy es de otros contextos.
- Riesgo de ruido ante ataques que generan muchas alertas.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué contexto envía el correo?
- ¿Todas las alertas o solo algunos tipos?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Canal de envío de correo acordado con el contexto que lo posea.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
