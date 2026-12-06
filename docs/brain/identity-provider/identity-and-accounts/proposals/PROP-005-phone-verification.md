# PROP-005 — Verificación del teléfono y su uso como identificador

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-12-02 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-014, FR-036, FR-047, BR-016 |
| Historias relacionadas | [US-004](../user-stories/US-004-profile-and-password-validation.md), [US-006](../user-stories/US-006-view-and-edit-profile.md), [US-011](../user-stories/US-011-password-verification-for-authentication.md) |

## Resumen

Comprobar que el usuario controla su teléfono y permitirle iniciar sesión con él.

## Problema u oportunidad

Hay personas que recuerdan su teléfono mejor que su correo. Sin verificación, usarlo como identificador permitiría ocupar números ajenos.

## Por qué queda fuera del MVP

El usuario limitó la verificación del MVP al correo y dejó el teléfono como dato de contacto (2026-12-02).

## Comportamiento propuesto

- (candidato) Cuando el usuario envía el código recibido en su teléfono, el servicio de cuentas deberá marcarlo como verificado.
- (candidato) Si otra cuenta tiene verificado ese teléfono, entonces el servicio de cuentas deberá rechazar la verificación.
- (candidato) Cuando `authentication` envía un teléfono verificado como identificador, el servicio de cuentas deberá buscar la cuenta por él.

## Dependencias con el MVP

- BR-016: el teléfono dejaría de ser solo contacto.
- `authentication`: BR-003, y [PROP-001](../../authentication/proposals/PROP-001-sms-otp.md) sobre SMS.

## Impacto y riesgos

- Modifica BR-016 y la BR-003 de `authentication`.
- Coste por mensaje, reciclaje de números y SIM swapping.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué canal se usa: SMS o WhatsApp?
- ¿Qué pasa con los teléfonos repetidos que ya existan?

## Criterios de promoción

- Canal y proveedor elegidos.
- Regla para teléfonos repetidos definida.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-02 | Fuera del MVP: el teléfono es solo un dato de contacto | Usuario |
