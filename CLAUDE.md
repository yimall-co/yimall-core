# Yimall

## Convenciones

### UI/UX

| Concepto | Uso |
| --- | --- |
| Stepper | ... |

## Stack

El stack es definido por aplicaciones (`docs/brain/<app>/README.md`). Cada aplicación define que lenguaje utilizar, que librerías, versiones, etc. Lo que queda definido en está sección, son los aspectos generales. Por ejemplo: base de datos

| Componente | Valor | Versión |
| --- | --- | --- |
| Base de datos | Postgres | lts |

**lts:** última versión estable.

## Reglas no negociables

- No realizar commits. Todo cambio en el código requiere revisión y aprobación humana.
- El .gitignore global tiene prioridad. Cada aplicación en `apps/<app name>` tiene su propio .gitignore, pero este solo ignora lo específico de cada tecnología.
