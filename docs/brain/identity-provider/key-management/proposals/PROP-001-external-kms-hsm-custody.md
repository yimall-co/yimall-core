# PROP-001 — Custodia de claves privadas en KMS o HSM externo

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Ítem fuera del alcance del SPEC — 2026-11-24 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-031, FR-032, FR-033, BR-009, NFR-001 |
| Historias relacionadas | [US-012](../user-stories/US-012-encrypted-private-key-custody.md) |

## Resumen

Guardar las claves privadas del Identity Provider en un KMS o HSM externo (por ejemplo, AWS KMS o HashiCorp Vault), de forma que el material privado nunca salga de él y el Identity Provider solo le pida firmas y descifrados.

## Problema u oportunidad

En el MVP el material privado vive en Postgres cifrado con una clave maestra (BR-009). Quien obtenga a la vez la base de datos y la clave maestra obtiene las claves privadas. Un KMS o HSM elimina ese riesgo y deja registro externo de cada uso.

## Por qué queda fuera del MVP

Decisión del usuario (2026-11-24): "De momento postgres cifrado, el KMS/HSM externo queda como propuesta."

## Comportamiento propuesto

- (candidato) Donde el despliegue configure un KMS o HSM, el gestor de claves deberá generar las claves dentro de él y firmar y descifrar mediante él, sin guardar material privado en Postgres.
- (candidato) Si el KMS o HSM no responde, entonces el gestor de claves deberá rechazar las solicitudes de firma y de descifrado.

## Dependencias con el MVP

- La interfaz de firma y descifrado de US-004 y US-005 no cambia para `authorization`.
- El ciclo de vida de las claves (sección 11 del SPEC) se mantiene.

## Impacto y riesgos

- Latencia: una firma remota puede no cumplir NFR-003 (p95 ≤ 50 ms).
- Soporte de algoritmos: hay que confirmar que el proveedor elegido admite EdDSA (Ed25519).
- Migración de las claves existentes o rotación forzada al activarlo.

## Preguntas abiertas

- ¿Qué proveedor (nube o local)?
- ¿Se migran las claves vigentes o se rotan todas al activarlo?
- ¿Cuál es el comportamiento ante la caída del proveedor?

## Criterios de promoción

- Decisión del usuario sobre el proveedor y su coste.
- Verificar que el proveedor cumple NFR-003 y admite los algoritmos de BR-001 y BR-002.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-24 | Propuesta | Usuario |
