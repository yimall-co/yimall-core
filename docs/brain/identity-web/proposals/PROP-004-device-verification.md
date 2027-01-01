# PROP-004 — Verificación de dispositivo

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-001, FR-039 |
| Historias relacionadas | US-001, US-009 |

## Resumen

Pantalla para escribir el código que muestra un televisor u otro dispositivo y autorizarlo ([US-012 de `authentication`](../../identity-provider/authentication/user-stories/US-012-device-verification-page.md)).

## Problema u oportunidad

Permite iniciar sesión en dispositivos sin un teclado cómodo.

## Por qué está fuera del MVP

El flujo está bloqueado en el motor por la OQ-005 de `authentication`.

## Comportamiento propuesto

- (candidato) Cuando la persona escriba un código de dispositivo válido, la interfaz deberá mostrar la aplicación y pedir confirmar o rechazar.

## Dependencias con el MVP

- Inicio de sesión (US-002) y consentimiento (US-009).

## Impacto y riesgos

- Es un flujo expuesto a phishing: requiere las mitigaciones del motor.

## Preguntas abiertas

- Las de la OQ-005 de `authentication`.

## Criterios de promoción

- Se resuelve la OQ-005 de `authentication`.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
