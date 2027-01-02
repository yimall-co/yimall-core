# PROP-007 — CAPTCHA en el autorregistro

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-12-02 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-001, FR-012, NFR-012, BR-007 |
| Historias relacionadas | [US-001](../user-stories/US-001-self-registration.md), [US-003](../user-stories/US-003-repeated-registration-and-rate-limit.md) |

## Resumen

Añadir un desafío que distinga personas de programas en el autorregistro.

## Problema u oportunidad

El límite de 10 altas por hora e IP no detiene a quien usa muchas direcciones IP.

## Por qué queda fuera del MVP

El CAPTCHA elegido chocaba con la regla de funcionar sin JavaScript y el usuario decidió dejarlo como propuesta (2026-12-02).

## Comportamiento propuesto

- (candidato) Cuando el visitante envía el autorregistro sin superar el desafío, el servicio de cuentas deberá rechazarlo.

## Dependencias con el MVP

- FR-012 y BR-007: se sumaría al límite por IP.
- Accesibilidad de las pantallas (NFR-001 de `identity-web`) y ausencia de recursos de terceros (FR-060 de `identity-web`). Desde v0.13.0 las pantallas requieren JavaScript, así que ese motivo ya no aplica.

## Impacto y riesgos

- Puede modificar NFR-012.
- Puede enviar datos del visitante a un tercero y bajar las altas completadas (meta ≥ 80 %).
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Servicio externo o desafío propio?
- ¿Se muestra siempre o solo ante abuso?

## Criterios de promoción

- Abuso observado que el límite por IP no contiene.
- Alternativa accesible definida.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-02 | Fuera del MVP: queda solo el límite por IP | Usuario |
