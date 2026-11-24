# Trucker

## Convenciones

...

## Stack

El stack es definido por aplicaciones (`docs/brain/<app>/README.md`). Cada aplicación define que lenguaje utilizar, que librerías, versiones, etc. Lo que queda definido en está sección, son los aspectos generales. Por ejemplo: base de datos

| Componente | Valor |
| ---------- | ----- |
| Base de datos | Postgres@latest |

## Reglas no negociables

- No realizar commits. Todo cambio en el código requiere revisión y aprobación humana.
- El .gitignore global tiene prioridad. Cada aplicación en `apps/<app name>` tiene su propio .gitignore, pero este solo ignora lo específico de cada tecnología.
<!-- - Debes tener siempre el contexto de `docs/SPEC.md` -->
