# PROP-002 — Passkeys / WebAuthn

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-022, FR-029, FR-040, BR-004, BR-005, BR-021 |
| Historias relacionadas | [US-003](../user-stories/US-003-password-login.md), [US-004](../user-stories/US-004-second-factor.md), [US-005](../user-stories/US-005-factor-enrollment-during-login.md) |

## Resumen

Permitir que el usuario final se autentique con una passkey (credencial WebAuthn ligada a su dispositivo o a su gestor de credenciales), como segundo factor o como método sin contraseña.

## Problema u oportunidad

Las contraseñas y los códigos de un solo uso se pueden robar por phishing. Una passkey está ligada al dominio del Identity Provider y no se puede reutilizar en un sitio falso, lo que protege al usuario final contra la suplantación y reduce la fricción del inicio de sesión.

## Por qué queda fuera del MVP

Decisión del usuario durante la entrevista del SPEC (2026-11-26): fuera del MVP.

## Comportamiento propuesto

- (candidato) Cuando el usuario elige passkey en la inscripción de factor, el servicio de autenticación deberá registrar una credencial WebAuthn y pedir a `identity-and-accounts` que la guarde.
- (candidato) Cuando el usuario tiene una passkey inscrita, la pantalla de segundo factor deberá ofrecerla.
- (candidato) Donde se habilite el inicio de sesión sin contraseña, el servicio de autenticación deberá permitir autenticar solo con una passkey.

## Dependencias con el MVP

- FR-029, FR-040 y las historias [US-004](../user-stories/US-004-second-factor.md) y [US-005](../user-stories/US-005-factor-enrollment-during-login.md): factores ofrecidos e inscripción.
- BR-005: añadiría valores de `acr` y `amr` (por ejemplo `hwk`/`swk` de RFC 8176).
- BR-021: WebAuthn exige JavaScript en el navegador. Desde v0.14.0 las pantallas lo requieren, así que ya no hay conflicto; las pantallas serían la [PROP-002 de `identity-web`](../../../identity-web/proposals/PROP-002-passkeys.md).
- `identity-and-accounts`: guardar credenciales WebAuthn.

## Impacto y riesgos

- Modifica BR-005 y BR-021, y el ACR admitido (BR-016 de `authorization`).
- El inicio de sesión sin contraseña cambiaría el flujo de la sección 9 y la política de recuperación.
- Compatibilidad de navegadores y recuperación ante la pérdida del dispositivo.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Passkey solo como segundo factor o también sin contraseña?
- ~~¿Cómo se concilia con la regla de pantallas sin JavaScript (BR-021, NFR-011)?~~ Respondida (2027-01-01): las pantallas requieren JavaScript (ADR-006).
- ¿Qué valores de `acr` y `amr` se entregan?
- ¿Cómo se recupera una cuenta cuyo único método es una passkey perdida?

## Criterios de promoción

- Decisión del usuario.
- Decisión explícita sobre BR-021 para las pantallas WebAuthn.
- `authorization` admite los nuevos valores de ACR.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: fuera del MVP | Usuario |
