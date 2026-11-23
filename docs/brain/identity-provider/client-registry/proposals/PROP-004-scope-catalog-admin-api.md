# PROP-004 — Catálogo de scopes administrable por API

| Campo | Valor |
|---|---|
| Estado | `proposed` |
| Origen | Elemento fuera de alcance del SPEC — 2026-11-23 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-037, BR-006, BR-017 |
| Historias relacionadas | [US-005](../user-stories/US-005-scope-trimming.md) |

## Resumen

Permitir que el administrador cree, modifique y retire scopes del catálogo, y cambie la lista de scopes permitidos para cada nivel de confianza, mediante la API de administración y sin desplegar una nueva versión.

## Problema u oportunidad

En el MVP, el catálogo de scopes vive en la configuración del Identity Provider y cada cambio exige un despliegue (BR-017). Para el **administrador**, eso hace lento habilitar un scope nuevo para una integración o retirar uno de los terceros ante un incidente. Un catálogo administrable por API acorta ese ciclo y deja el cambio auditado.

## Por qué está fuera del MVP

En el MVP el catálogo se define en configuración y requiere despliegue (BR-017).

## Comportamiento propuesto

- (candidato) Cuando el administrador cree un scope en el catálogo, el registro deberá añadirlo sin requerir un despliegue.
- (candidato) Cuando el administrador cambie la lista de scopes permitidos de un nivel de confianza, el registro deberá aplicar la nueva lista en los registros y actualizaciones posteriores (recorte de BR-006).
- (candidato) Cuando el administrador modifique el catálogo de scopes, el registro deberá guardar un evento de auditoría con el cambio.

Este comportamiento reemplazaría BR-017 y modificaría el origen de la lista que usa FR-037.

## Dependencias del MVP

- Recorte de scopes: FR-037, FR-038, BR-006 ([US-005](../user-stories/US-005-scope-trimming.md)).
- API de administración y autenticación del administrador mediante el contexto `identity-and-accounts` (FR-070).
- Auditoría (FR-087 a FR-089).

## Impacto y riesgos

- Un cambio erróneo de la lista de un nivel de confianza afecta de inmediato a todos los registros nuevos.
- Queda por decidir el efecto de un cambio del catálogo sobre los scopes ya registrados por los clientes. OQ-008 solo resolvió el cambio de nivel de confianza: los scopes se recortan a la lista del nuevo nivel (FR-082).
- El MVP no debe bloquearla: el recorte de scopes debe leer el catálogo como una fuente de datos, sin que el MVP implemente su administración.

## Preguntas abiertas

- ¿Qué pasa con los scopes ya registrados de los clientes cuando se retira un scope o cambia la lista de un nivel? (Para el cambio de nivel de un cliente, FR-082 ya los recorta.)
- ¿Se necesita versionar el catálogo o poder revertir un cambio?
- ¿Quién, además del administrador, puede proponer scopes nuevos?

## Criterios de promoción

- La frecuencia de cambios del catálogo hace costoso desplegar por cada uno.
- Está resuelto OQ-001 (contenido inicial del catálogo) y está decidido el efecto de un cambio del catálogo sobre los scopes registrados.
- El SPEC se actualiza primero, reemplazando BR-017.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-23 | Propuesta | Usuario |
