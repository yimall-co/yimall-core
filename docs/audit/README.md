# Registro de Interventorías de Arquitectura e Ingeniería

Este directorio conserva el historial versionado y auditable de las interventorías técnicas realizadas sobre el ecosistema **Yimall**, sus especificaciones y sus aplicaciones. Su propósito es mantener trazabilidad cronológica sobre el estado arquitectónico, los riesgos detectados y el cierre verificable de compromisos antes de avanzar entre hitos mayores.

## Tabla maestra de trazabilidad de interventorías

| N.º Interventoría | Fecha | Alcance | Referencia Git | Dictamen | Estado de recomendaciones | Documento |
| --- | --- | --- | --- | --- | --- | --- |
| `AUDIT-001` | `2026-12-06` | Repositorio global y `apps/identity-provider` (`client-registry`) | `b44da2c` | Favorable en diseño táctico; condicionado en arquitectura macro y operación antes del 2.º Bounded Context | Abierta (`ADR-001..003` aceptados el `2026-12-07`; `P0`/`P1`/`P2` pendientes en código) | [AUDIT-001-arquitectura-inicial.md](./AUDIT-001-arquitectura-inicial.md) |
| `AUDIT-002` | `2026-12-30` | Marca y sistema visual (`docs/brand/` y pantallas de `apps/identity-provider`) | `4e29285` | Favorable en identidad visual; condicionado en posicionamiento, archivos de marca y aplicaciones | En progreso (reglas de marca, correo, logos, manual, mockups y archivos web resueltos; pendientes la consulta en la SIC, las acciones `P1` y el nombre del marketplace) | [AUDIT-002-marca-y-sistema-visual.md](./AUDIT-002-marca-y-sistema-visual.md) |

## Convención de numeración y ciclo de vida

Cada nueva interventoría debe registrarse en la tabla maestra siguiendo estas reglas de trazabilidad:

| Regla | Definición |
| --- | --- |
| **Identificador secuencial** | Formato inmutable `AUDIT-XXX` (`AUDIT-001`, `AUDIT-002`, `AUDIT-003`, ...), asignado en orden estrictamente cronológico. |
| **Nombre de archivo** | `./AUDIT-XXX-<alcance-en-kebab-case>.md` (ejemplo: `AUDIT-001-arquitectura-inicial.md`). |
| **Referencia Git** | Hash corto del commit evaluado al momento del corte de interventoría, garantizando reproducibilidad histórica. |
| **Verificación cruzada** | Toda interventoría posterior debe auditar explícitamente la lista de chequeo (`P0`, `P1`, `P2`) pendiente de la interventoría previa antes de actualizar su estado. |

### Estados válidos de recomendaciones

| Estado | Significado normativo |
| --- | --- |
| `Abierta` | Informe emitido con acciones `P0`/`P1`/`P2` pendientes de inicio o cierre verificable. |
| `En progreso` | Acciones bloqueantes (`P0`) cerradas o en ejecución parcial, con compromisos `P1`/`P2` aún abiertos. |
| `Cerrada` | Todas las recomendaciones comprometidas para el hito fueron verificadas con evidencia en código o documentación. |
| `Superada por AUDIT-XXX` | Los hallazgos pendientes fueron absorbidos, reclasificados o reevaluados formalmente en una interventoría posterior `AUDIT-XXX`. |
