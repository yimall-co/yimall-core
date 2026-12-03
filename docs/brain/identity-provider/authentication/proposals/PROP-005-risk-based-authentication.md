# PROP-005 — Autenticación adaptativa por riesgo

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-027, FR-070 a FR-074, BR-004, BR-011, BR-016 |
| Historias relacionadas | [US-004](../user-stories/US-004-second-factor.md), [US-010](../user-stories/US-010-failed-attempts-lockout.md), [US-011](../user-stories/US-011-security-notifications.md) |

## Resumen

Ajustar los pasos del inicio de sesión según el riesgo estimado de cada intento (navegador desconocido, ubicación o red inusual, patrones de ataque), por ejemplo pidiendo un factor adicional o bloqueando solo cuando el riesgo es alto.

## Problema u oportunidad

En el MVP las reglas son fijas: el segundo factor se pide siempre que haya uno inscrito (BR-004), el bloqueo es por par (identificador, IP) tras 10 fallos (BR-011) y el navegador nuevo solo genera un aviso (BR-016). Una evaluación de riesgo permitiría endurecer la autenticación ante intentos sospechosos y suavizarla en contextos conocidos.

## Por qué queda fuera del MVP

Decisión del usuario durante la entrevista del SPEC (2026-11-26): fuera del MVP.

## Comportamiento propuesto

- (candidato) Cuando un intento de inicio de sesión supera un umbral de riesgo, el servicio de autenticación deberá exigir un paso adicional de verificación.
- (candidato) El servicio de autenticación deberá registrar en la auditoría la evaluación de riesgo de cada intento.

## Dependencias con el MVP

- FR-073 y FR-074 ([US-011](../user-stories/US-011-security-notifications.md)): el navegador conocido sería una señal de riesgo.
- FR-070 a FR-072 ([US-010](../user-stories/US-010-failed-attempts-lockout.md)): el contador de fallos sería otra señal.
- FR-085 y FR-086: los eventos de auditoría servirían de historial.

## Impacto y riesgos

- Podría modificar BR-004 (cuándo se pide el segundo factor) y BR-011.
- Usar ubicación o red implica tratar más datos personales.
- Riesgo de falsos positivos que bloqueen a usuarios legítimos.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué señales de riesgo se usan y con qué umbrales?
- ¿Puede el riesgo bajo omitir el segundo factor de un usuario que lo tiene inscrito, o solo puede añadir pasos?
- ¿Se usa un servicio externo o reglas propias?

## Criterios de promoción

- Decisión del usuario.
- Datos de auditoría suficientes para calibrar umbrales.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: fuera del MVP | Usuario |
