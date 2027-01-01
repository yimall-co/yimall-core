# PROP-006 — Consola de administración

| Campo | Valor |
| --- | --- |
| Estado | propuesta |
| Origen | Elemento fuera del alcance de la SPEC — 2027-01-01 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | ninguno |
| Historias relacionadas | ninguna |

## Resumen

Interfaz para las API de administración: cuentas, clientes, claves, auditoría y alertas.

## Problema u oportunidad

Hoy el administrador solo puede usar las API.

## Por qué está fuera del MVP

El usuario definió el MVP con los flujos de la persona usuaria. La administración no tiene pantallas hoy.

## Comportamiento propuesto

- (candidato) Donde la sesión sea de un administrador con segundo factor, la consola deberá ofrecer las operaciones de las API de administración.

## Dependencias con el MVP

- Componentes y sesión de «Mi cuenta» (US-010).

## Impacto y riesgos

- Aumenta mucho el alcance y el riesgo: conviene una aplicación separada de la página de contraseñas.

## Preguntas abiertas

- ¿Es parte de `identity-web` o una aplicación propia? Recomendación: propia.

## Criterios de promoción

- El volumen de soporte hace insuficientes las API.

## Registro de decisiones

| Fecha | Decisión | Por |
| --- | --- | --- |
| 2027-01-01 | Propuesta | `briancastro-bc` y Claude |
