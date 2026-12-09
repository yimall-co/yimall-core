# PROP-007 — Más eventos CAEP y RISC

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-07 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | BR-016, FR-046 |
| Historias relacionadas | [US-014](../user-stories/US-014-set-format-and-session-revoked.md) |

## Resumen

Emitir más tipos de evento de CAEP y RISC, por ejemplo `token-claims-change`, `assurance-level-change`, `device-compliance-change` o `identifier-changed`.

## Problema u oportunidad

El MVP emite seis eventos (BR-016). Otros cambios relevantes para los clientes, como un cambio de correo o del nivel de autenticación, no se señalan.

## Por qué queda fuera del MVP

Decisión del usuario (2026-12-07): queda fuera del MVP.

## Comportamiento propuesto

- (candidata) Cuando cambie el correo de un usuario, el servicio de seguridad deberá emitir un SET RISC `identifier-changed` a sus destinatarios.
- (candidata) Cuando cambie un claim emitido en los tokens de un usuario, el servicio de seguridad deberá emitir un SET CAEP `token-claims-change` a sus destinatarios.

## Dependencias con el MVP

- Formato de SET, destinatarios y entrega (FR-049 a FR-062); los eventos nuevos se añadirían al mapeo de BR-016 y a los metadatos (FR-036).

## Impacto y riesgos

- Algunos eventos (`device-compliance-change`) no tienen hoy un contexto de origen.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué eventos concretos y qué evento de origen dispara cada uno?

## Criterios de promoción

- Decisión del usuario de incluirla.
- Mapeo de cada evento a su origen y destinatarios aprobado por el usuario.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-07 | Propuesta | Usuario |
