# PROP-004 — Google Analytics 4

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2026-12-31 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-046, FR-047 |
| Historias relacionadas | ninguna |

## Resumen

Analítica con embudos y conexión con anuncios de Google.

## Problema u oportunidad

La analítica sin cookies no relaciona visitas de una misma persona ni campañas pagadas.

## Por qué está fuera del MVP

El usuario eligió medir sin cookies.

## Comportamiento propuesto

- (candidato) Si la persona no acepta las cookies de medición, entonces el portal deberá no cargar Google Analytics.

## Dependencias con el MVP

- Eventos de contacto (US-014).

## Impacto y riesgos

- Necesita un aviso de consentimiento y agrega peso a la carga (NFR-001 y NFR-004).

## Preguntas abiertas

- ¿Habrá campañas pagadas en Google?

## Criterios de promoción

- Yimall invierte en anuncios y necesita medir su retorno.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2026-12-31 | Propuesta | `briancastro-bc` |
| 2026-12-31 | Documento aprobado; sigue fuera del MVP | `briancastro-bc` |
