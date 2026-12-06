# PROP-006 — Verificación de identidad con documento

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-12-02 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-046, BR-002 |
| Historias relacionadas | [US-004](../user-stories/US-004-profile-and-password-validation.md), [US-013](../user-stories/US-013-account-data-for-authorization.md) |

## Resumen

Comprobar la identidad legal de una persona con un documento y entregar ese resultado a los clientes autorizados.

## Problema u oportunidad

Algunas operaciones requieren saber quién es legalmente la persona. El MVP solo prueba que controla su correo.

## Por qué queda fuera del MVP

El usuario limitó la verificación del MVP al correo (2026-12-02).

## Comportamiento propuesto

- (candidato) Cuando la persona supera la verificación de su documento, el servicio de cuentas deberá registrar el nivel, el método y el instante.
- (candidato) Cuando un cliente autorizado pide los claims verificados, el servicio de cuentas deberá entregarlos a `authorization`.

## Dependencias con el MVP

- FR-046: ampliaría los datos entregados.
- [OpenID Connect for Identity Assurance](https://openid.net/specs/openid-connect-4-identity-assurance-1_0.html) como referencia.

## Impacto y riesgos

- Trata datos de identidad y quizá biométricos, que son sensibles en la Ley 1581 de 2012.
- Coste y dependencia de un proveedor.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué documentos y países se admiten?
- ¿Qué proveedor se usa y cuánto se conservan las evidencias?

## Criterios de promoción

- Una aplicación concreta lo exige.
- Revisión legal y proveedor elegidos.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-02 | Fuera del MVP: solo se verifica el correo | Usuario |
