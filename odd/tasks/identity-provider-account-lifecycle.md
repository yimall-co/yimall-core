# Feature: identity-provider · ciclo de vida de la cuenta

- **Objetivo:** que un administrador desactive, reactive, borre y cancele el borrado de una cuenta; eliminar los datos al terminar la gracia; y avisar cada baja a `authentication`, `authorization` y `consent-and-grants`.
- **Rama y entrega:** `feat/oidc-ui`, **sin commits** (`AGENTS.md`). Estrategia `ask-on-risk`.
- **Pruebas:** `cargo test` en `apps/identity-provider` con `TEST_DATABASE_URL` hacia `postgres-test`. Espejo Engram: **PENDIENTE** (herramientas no disponibles en la sesión).

## Specs

Fuente normativa: SPEC de `identity-and-accounts` v0.10.0 (US-010, US-014, US-021) y de `authentication` v0.12.1 (US-008). Ante una diferencia manda la SPEC.

- **S1 (FR-075 a FR-078, FR-093, FR-092).** Desactivar una activa; reactivar una desactivada; borrar una activa o desactivada («`en borrado` con 30 días de gracia y sin enlace de cancelación para el usuario»); cancelar devuelve la cuenta «al estado que tenía antes del borrado». Otra transición: 409 `invalid_state_transition`. Inexistente o borrada: 404 `not_found`.
- **S2 (FR-094).** Borrar una cuenta pendiente la pasa «al instante a `borrada`», elimina sus datos, libera correo y alias, y no avisa.
- **S3 (FR-067, FR-068, FR-104, BR-023).** Desactivarse o borrarse a sí mismo, o dejar al servicio sin administradores activos: 409 `conflict`. El rol se conserva durante la baja.
- **S4 (FR-079, FR-081).** «Cuando el administrador … desactiva, reactiva o borra una cuenta, el servicio de cuentas deberá avisar al usuario por correo». Un correo que falla se audita y no se reintenta.
- **S5 (FR-034, FR-035, FR-087).** Al terminar la gracia, «en un máximo de 24 horas», se eliminan perfil, correo, contraseña, factores, códigos y rol; quedan `sub`, estado `borrada` y términos.
- **S6 (FR-049, FR-050).** Cada baja se avisa a los tres contextos, a 1, 2, 4 y 8 segundos y así hasta 5 minutos; «solo se avisa» a quien no confirmó.
- **S7 (FR-058, FR-103 de `authentication`).** El aviso cierra todas las sesiones de la cuenta con la causa `baja de cuenta`; repetido, se confirma sin volver a avisar.
- **S8 (FR-073, FR-107; FR-056 y FR-081 de `audit-and-security`).** Cada cambio de estado se audita y se publica en la misma transacción; reactivar y cancelar el borrado generan `account-enabled`.

Fuera: US-009, el borrado por el propio usuario. Depende de US-006 («Mi cuenta», su sesión y `max_age=300`), que es el siguiente bloque. NFR-015 (copias de seguridad) es de operación.

### ADR aplicables

| ADR | Cómo se cumple |
| --- | --- |
| ADR-001 | Sin `unsafe`; `rustfmt` y `clippy -D warnings` limpios |
| ADR-002 | Tablas solo en `idp_identity_and_accounts`; los avisos cruzan por ACL en proceso; lecturas sin `FOR UPDATE` |
| ADR-003, ADR-005 | Entidad por tabla nueva; `sea_orm` solo en `infrastructure` |
| ADR-004 | Los avisos son suscriptores del outbox del contexto: reintentos, orden y confirmación por suscriptor son los del relay |

## Tasks

| ID | Tarea | Specs | Ruta | Estado |
| --- | --- | --- | --- | --- |
| T-01 | Dominio, casos de uso, persistencia y API | S1 a S5, S8 | inline | hecha |
| T-02 | Cierre de sesiones por baja en `authentication` | S7 | inline | hecha |
| T-03 | Avisos a los tres contextos y cableado | S6, S8 | inline | hecha |
| T-04 | Documentación, suite completa y verificador independiente | todas | inline + verificador | hecha |

Riesgo: ítem 1 (eliminación irreversible de datos), ítem 2 y ítem 4.

## Decisiones (revisar)

- **D-1.** Al eliminar los datos se borra la fila de `accounts` y queda una en `erased_accounts` (`sub`, términos e instante): ningún dato personal puede sobrevivir en una columna olvidada. La fila de esa tabla **es** el estado `borrada`.
- **D-2. Rutas:** `POST /admin/accounts/{sub}/deactivate`, `/reactivate` y `/cancel-deletion`, y `DELETE /admin/accounts/{sub}`. Responden 200 con `sub`, `state` y `deletion_due_at`.
- **D-3.** El correo del borrado lleva la fecha, sin enlace. Cancelar el borrado no envía correo: FR-079 no lo nombra.
- **D-4.** Cancelar un borrado cuya gracia ya terminó responde 409 aunque los datos sigan ahí: FR-078 habla de «un borrado en gracia».
- **D-5.** `authorization` recibe el aviso antes que `authentication`, para que la revocación lleve el estado de la cuenta (reduce el hueco A-23 de `authorization`).

## Log

- **L1 (2027-01-01, usuario, literal):** «Sigue con el ciclo de vida de la cuenta»
- **L2 (2027-01-01), pruebas primero:** las pruebas del ciclo de vida se escribieron antes que el código, pero RED **no se observó** al ejecutarlas, salvo en los casos de L3.
- **L3 (2027-01-01), verificador independiente (solo lectura):** S1 a S6 y S8 cumplen; S7, parcial. Sin bloqueos.
	- **Corregido, carrera de inicio de sesión:** si la cuenta se daba de baja mientras se verificaba la contraseña o el segundo factor, quedaba una sesión que volvía a valer al reactivarla. Ahora, tras guardar la sesión, se vuelve a mirar la cuenta (`keep_if_active`), también en la recuperación. RED y GREEN en `an_account_deactivated_during_the_login_keeps_no_session` y `…_during_the_second_factor_…`; el camino de recuperación no tiene prueba propia. El verificador no revisó esta corrección.
	- **Añadido:** concesiones eliminadas con la cuenta, de extremo a extremo; reintentos con cada uno de los tres contextos sin confirmar.
	- **Queda como riesgo:** con `authorization` deshabilitado, `consent-and-grants` no recibe el aviso y conserva las concesiones de una cuenta eliminada.
	- **Queda como riesgo:** si `authorization` falla al recibir el aviso, el cierre de sesiones revoca los tokens sin el estado de la cuenta y se pierde `account-disabled` (A-23 de `authorization`).
	- **Sin prueba:** la tarea periódica en marcha (sí su caso de uso), cancelar a la vez que se elimina, `account-enabled` de extremo a extremo y la bajada de la migración.
- **L4 (2027-01-01), decisiones de SPEC pendientes del usuario:**
	- **`account-purged` no se emite.** Al quedar `en borrado` se revocan todos los tokens; al eliminarse ya no hay nada que revocar, y `authorization` solo publica el evento «cuando revoque tokens» (FR-140). FR-055 de `audit-and-security` lo necesita. Hay que decidir quién avisa la eliminación.
	- **Cancelar el borrado de una cuenta que estaba desactivada** emite `account-enabled` (FR-081 de `audit-and-security`, al pie de la letra), aunque la cuenta sigue desactivada.
- **L5 (2027-01-01), cierre:** suite completa con PostgreSQL 19, 95 binarios: 3525 superadas, 0 fallidas, 1 ignorada (medición). `clippy -D warnings` y `fmt --check`, limpios. Sin probar: `serve()` con TLS real y los correos por SMTP real.
	- **Siguiente paso:** «Mi cuenta» (US-006), que habilita US-009, US-007 y US-008 de `identity-and-accounts`.
- **L6 (2027-01-01, usuario, literal):** «Sí, apruebo US-014 y ambas recomendaciones, ajusta SPEC y código». Resuelve las dos decisiones de L4.
	- **SPEC:** `audit-and-security` v0.3.0 (FR-087 nuevo; FR-055, FR-081, BR-016 y BR-023 modificados; US-016) e `identity-and-accounts` v0.11.0 (FR-107; US-014 pasa a `ready`; US-025 gana un escenario y sigue en `draft`).
	- **Código:** `account_deleted` genera `account-purged` para los `client_id` guardados, una sola vez. `account_deletion_canceled` lleva `account_state` (`activa` o `desactivada`) y solo el primero genera `account-enabled`.
	- **Evidencia:** RED y GREEN en `fr087_…` y `fr081_…` (`generate_signals/tests.rs`); `account-purged` de extremo a extremo en `authz_app.rs`, en memoria y PostgreSQL. Suite completa: 95 binarios, 3527 superadas, 0 fallidas, 1 ignorada. `clippy` y `fmt`, limpios. Sin verificador independiente para este ajuste.
	- **Hueco que queda (decisión del usuario):** si la cuenta se **desactiva y después se borra**, los tokens ya se revocaron al desactivarla. No hay revocación `en borrado`, no se guarda ningún `client_id` (FR-080) y nadie recibe `account-purged`. Se cerraría guardándolos también al pasar a `desactivada`.
- **L7 (2027-01-01, usuario, literal):** «Apruebo». Cierra el hueco de L6.
	- **SPEC:** `audit-and-security` v0.4.0: FR-054 guarda los `client_id` también al desactivar; FR-055, FR-087, BR-023 y US-016, alineados. Se conservan al reactivar: ese cliente sigue teniendo datos de la persona.
	- **Evidencia:** RED y GREEN en `fr054_an_account_deactivated_and_then_erased_is_purged_at_its_clients`. `clippy` y `fmt`, limpios. Suite completa: 3526 superadas, 2 fallidas, 1 ignorada.
	- **Las 2 fallidas son intermitentes y ajenas:** `authn_notifications::a_notice_that_does_not_answer_does_not_hold_the_flow` (memoria y PostgreSQL) exige menos de 1,5 s de reloj real y tardó 1,57 y 1,73 s con la máquina cargada. Aislada pasó 5 de 5 veces en unos 0,5 s, y su binario completo, 2 de 2. No se cambió el umbral.
