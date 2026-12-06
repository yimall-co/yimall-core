# PROP-001 — Código de un solo uso por SMS como segundo factor

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-029, FR-030 a FR-034, FR-039, FR-040, FR-043, BR-004, BR-005, BR-008, BR-017 |
| Historias relacionadas | [US-004](../user-stories/US-004-second-factor.md), [US-005](../user-stories/US-005-factor-enrollment-during-login.md) |

## Resumen

Permitir que el usuario final inscriba su teléfono y reciba por SMS un código de un solo uso como segundo factor, a través de un proveedor SMS externo.

## Problema u oportunidad

En el MVP, el segundo factor es TOTP, código por correo o código de respaldo. Un usuario sin app autenticadora y con acceso limitado a su correo desde el móvil no tiene un factor cómodo. Un código por SMS es un canal familiar para muchos usuarios.

## Por qué queda fuera del MVP

Durante la entrevista del SPEC se eligió un proveedor SMS como sistema externo, pero el usuario decidió dejar el factor por SMS fuera del MVP (2026-11-26).

## Comportamiento propuesto

- (candidato) Cuando el usuario elige SMS en la inscripción de factor, el servicio de autenticación deberá enviar un código al teléfono indicado y, al recibirlo válido, pedir a `identity-and-accounts` que guarde el factor.
- (candidato) Cuando el usuario pide un código por SMS en la pantalla de segundo factor, el servicio de autenticación deberá generarlo y enviarlo al teléfono inscrito mediante el proveedor SMS.
- (candidato) Si el proveedor SMS no acepta el envío, entonces el servicio de autenticación deberá ofrecer los otros factores inscritos sin autenticar al usuario (mismo criterio que BR-017).

## Dependencias con el MVP

- FR-029 y [US-004](../user-stories/US-004-second-factor.md): la pantalla de segundo factor ofrecería SMS cuando esté inscrito.
- FR-040 y [US-005](../user-stories/US-005-factor-enrollment-during-login.md): la inscripción ofrecería SMS.
- BR-005: el `amr` de un código por SMS (por ejemplo, si se añade `sms` según RFC 8176) modificaría la tabla de BR-005.
- `identity-and-accounts`: guardar un factor de tipo SMS y el teléfono verificado.

## Impacto y riesgos

- Modifica FR-029, FR-040 y BR-005.
- El SMS es un factor débil frente al SIM swapping y la interceptación; las guías actuales lo consideran un autenticador restringido.
- Coste por mensaje y dependencia de un proveedor externo con disponibilidad propia.
- El MVP no debe bloquearlo: los factores se modelan como una lista de factores inscritos (FR-029). No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué proveedor SMS concreto y con qué contrato y coste?
- ¿Se reutilizan los límites del código por correo (6 dígitos, 10 minutos, 5 intentos, 3 envíos cada 15 minutos) o se definen otros?
- ¿Qué valor de `amr` se entrega para el SMS?
- ¿Se admite SMS como segundo factor en la recuperación de contraseña?

## Criterios de promoción

- Decisión del usuario.
- Verificación del teléfono disponible ([PROP-005 de `identity-and-accounts`](../../identity-and-accounts/proposals/PROP-005-phone-verification.md)).
- Proveedor SMS contratado y límites definidos.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: proveedor SMS elegido como sistema externo, factor fuera del MVP | Usuario |
| 2026-12-02 | El teléfono deja de ser identificador: es solo un dato de contacto en E.164 (OQ-004 respondida) | Usuario |
