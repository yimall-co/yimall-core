# PROP-005 — Foto de perfil

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-045, FR-046 |
| Historias relacionadas | US-010 |

## Resumen

Subir, cambiar y quitar la foto desde «Mi cuenta».

## Problema u oportunidad

Ayuda a reconocer la cuenta al elegir entre varias.

## Por qué está fuera del MVP

No hay almacenamiento de objetos elegido ([IDP-ADR-001](../../../adr/identity-provider/IDP-ADR-001-store-profile-pictures-in-an-object-store.md), Propuesto; OQ-017 de `identity-and-accounts`).

## Comportamiento propuesto

- (candidato) Cuando la persona elija una imagen admitida, la interfaz deberá mostrar una vista previa antes de guardarla.

## Dependencias con el MVP

- Perfil (US-010).

## Impacto y riesgos

- La CSP debe admitir el lugar desde donde se sirvan las fotos.

## Preguntas abiertas

- Las de IDP-ADR-001.

## Criterios de promoción

- IDP-ADR-001 aceptada y US-005 de `identity-and-accounts` lista.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
