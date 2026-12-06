# PROP-004 — Creación de cuentas por otras aplicaciones de Yimall

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-12-02 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-051, FR-052, BR-001, BR-020 |
| Historias relacionadas | [US-015](../user-stories/US-015-admin-creation-and-invitation.md) |

## Resumen

Permitir que una aplicación propia de Yimall cree cuentas mediante una API interna.

## Problema u oportunidad

Una aplicación que ya conoce a una persona tiene que enviarla al autorregistro o pedir a un administrador que la invite.

## Por qué queda fuera del MVP

El usuario eligió para el MVP autorregistro, alta del administrador e invitación, y no esta vía (2026-12-02).

## Comportamiento propuesto

- (candidato) Cuando un cliente propio autorizado pide crear una cuenta, el servicio de cuentas deberá crearla `pendiente` y enviar un enlace de alta.

## Dependencias con el MVP

- BR-001 y BR-020: añadiría una vía de alta.
- `authorization` y `client-registry`: scope para `client_credentials` y nivel propio.

## Impacto y riesgos

- Modifica BR-001.
- Una aplicación comprometida podría crear cuentas en masa.
- No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Qué scope y qué clientes lo permiten?
- ¿Qué límite de altas tiene cada cliente?

## Criterios de promoción

- Una aplicación concreta lo necesita.
- Scope y límites definidos.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-12-02 | Fuera del MVP | Usuario |
