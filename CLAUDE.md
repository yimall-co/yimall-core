# Yimall

@AGENTS.md

## Reglas exclusivas de Claude Code

| Ruta | Propósito |
| --- | --- |
| `docs/brain/<app>/<contexto>/` | Especificaciones normativas (*Spec-First*): requisitos EARS, reglas de negocio e historias de usuario en Gherkin. |
| `docs/brand/` | Identidad visual, activos de marca y lineamientos gráficos corporativos. |
| `docs/assets/<app>/` | Recursos de apoyo de cada aplicación que no son especificación ni código (mockups, diagramas, capturas), agrupados por tipo: p. ej. `docs/assets/web/mockups/`. Los activos de marca van en `docs/brand/`. |
| `docs/adr/` | Registros de Decisiones de Arquitectura (ADR) globales (`ADR-NNN`) e índice de la jerarquía. |
| `docs/adr/<app>/` | ADR propias de cada aplicación (`<PREFIJO>-ADR-NNN`, p. ej. `IDP-ADR-001`), con su propio índice `README.md`. |
| `docs/audit/` | Índice histórico e informes de trazabilidad de interventorías de arquitectura e ingeniería. |
| `odd/tasks/` | Seguimiento operativo de tareas e implementación bajo *Organic Driven Development* (ODD). |
| `apps/<app>/` | Código fuente, migraciones, pruebas y configuración específica de cada aplicación. |

Sin reglas propias por ahora.
