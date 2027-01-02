# PROP-001 — Inglés y otros idiomas

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | NFR-002, BR-005 |
| Historias relacionadas | US-014 |

## Resumen

Mostrar las pantallas de identidad en idiomas distintos del español, empezando por el inglés.

## Problema u oportunidad

El portal ya se publica en español e inglés: quien llega en inglés inicia sesión en español.

## Por qué está fuera del MVP

El usuario eligió solo español para el MVP (2027-01-01).

## Comportamiento propuesto

- (candidato) Cuando la aplicación pida un idioma admitido con `ui_locales`, la interfaz deberá mostrarse en ese idioma.
- (candidato) Cuando el motor entregue descripciones de permisos, deberá hacerlo en el idioma de la pantalla.

## Dependencias con el MVP

- Los textos de la interfaz viven separados de los componentes: hecho con plantillas JSON ([IDW-ADR-004](../../../adr/identity-web/IDW-ADR-004-translate-with-i18next-and-json-templates.md)).

## Impacto y riesgos

- Cambia la regla «solo español» en tres SPEC del motor, sus mensajes de error y sus correos.

## Preguntas abiertas

- ¿Qué decide el idioma: la aplicación, el navegador o la cuenta?

## Criterios de promoción

- Hay usuarios o clientes que lo necesitan.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
| 2027-01-01 | Se mantiene solo el español; las plantillas JSON se usan por consistencia, como fuente única de los textos | `briancastro-bc` |
