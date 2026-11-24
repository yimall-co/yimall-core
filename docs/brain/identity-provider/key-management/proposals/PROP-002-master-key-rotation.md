# PROP-002 — Rotación de la clave maestra

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Ítem fuera del alcance del SPEC — 2026-11-24 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-031, FR-033, BR-009 |
| Historias relacionadas | [US-012](../user-stories/US-012-encrypted-private-key-custody.md) |

## Resumen

Permitir cambiar la clave maestra que cifra el material privado en Postgres, volviendo a cifrar las claves guardadas sin perderlas.

## Problema u oportunidad

En el MVP la clave maestra es fija (BR-009). Si se filtra, o si una política exige renovarla, no hay forma de cambiarla sin perder el material privado guardado.

## Por qué queda fuera del MVP

Decisión del usuario (2026-11-24): la clave maestra no rota en el MVP.

## Comportamiento propuesto

- (candidato) Cuando el despliegue configure una clave maestra nueva junto con la anterior, el gestor de claves deberá volver a cifrar todo el material privado guardado con la clave nueva.
- (candidato) Mientras dure la transición, el gestor de claves deberá descifrar con cualquiera de las dos claves maestras.

## Dependencias con el MVP

- FR-031 (cifrado con la clave maestra) y FR-033 (comportamiento sin clave maestra válida).

## Impacto y riesgos

- Una transición interrumpida puede dejar material cifrado con claves distintas.
- Se solapa con PROP-001: un KMS puede sustituir la clave maestra.

## Preguntas abiertas

- ¿El cambio se hace al arrancar o mediante una operación del administrador?
- ¿Cuándo se puede retirar la clave maestra anterior?

## Criterios de promoción

- Decisión del usuario, y confirmar que PROP-001 no la sustituye.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-24 | Propuesta | Usuario |
