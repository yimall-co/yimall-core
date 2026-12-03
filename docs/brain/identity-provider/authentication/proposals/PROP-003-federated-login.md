# PROP-003 — Inicio de sesión social o federado

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-003, FR-022, FR-023, BR-001, BR-005 |
| Historias relacionadas | [US-001](../user-stories/US-001-authorization-contract.md), [US-003](../user-stories/US-003-password-login.md) |

## Resumen

Permitir que el usuario final inicie sesión con una cuenta de un proveedor externo de OpenID Connect (por ejemplo, un proveedor social o el de una empresa cliente) en lugar de su contraseña de Trucker.

## Problema u oportunidad

Algunos usuarios prefieren no crear ni recordar otra contraseña, y algunas empresas quieren que sus empleados entren con su propio proveedor de identidad. El inicio de sesión federado reduce la fricción del alta y del inicio de sesión.

## Por qué queda fuera del MVP

Decisión del usuario durante la entrevista del SPEC (2026-11-26): fuera del MVP.

## Comportamiento propuesto

- (candidato) La pantalla de inicio de sesión deberá ofrecer los proveedores externos configurados además del identificador y la contraseña.
- (candidato) Cuando el usuario vuelve de un proveedor externo con una autenticación válida, el servicio de autenticación deberá pedir a `identity-and-accounts` la cuenta vinculada a esa identidad externa y autenticar al usuario con ella.
- (candidato) Si la identidad externa no está vinculada a ninguna cuenta, entonces el servicio de autenticación deberá seguir la política de vinculación o alta que se defina.

## Dependencias con el MVP

- FR-022 y [US-003](../user-stories/US-003-password-login.md): la pantalla de inicio de sesión mostraría los proveedores.
- FR-003 y [US-001](../user-stories/US-001-authorization-contract.md): el resultado tendría `acr` y `amr` propios del método federado.
- BR-001: `identity-and-accounts` guardaría la vinculación con identidades externas.

## Impacto y riesgos

- Modifica FR-022 y BR-005.
- Riesgo de toma de cuenta si la vinculación por correo no verifica el correo del proveedor.
- Dependencia de la disponibilidad de terceros.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué proveedores concretos se admiten?
- ¿Se crea la cuenta automáticamente o solo se vinculan cuentas existentes?
- ¿El segundo factor de Trucker se pide también tras un inicio federado?
- ¿Qué `acr` y `amr` se entregan a `authorization`?

## Criterios de promoción

- Decisión del usuario y lista de proveedores.
- `identity-and-accounts` define la vinculación de identidades externas.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: fuera del MVP | Usuario |
