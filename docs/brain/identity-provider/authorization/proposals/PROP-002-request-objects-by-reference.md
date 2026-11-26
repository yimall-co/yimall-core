# PROP-002 — Request objects por referencia (`request_uri`)

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Ítem fuera del alcance del SPEC — 2026-11-24 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-024, FR-025, FR-026, FR-027, FR-028, FR-029, FR-108, FR-122, BR-024 |
| Historias relacionadas | [US-004](../user-stories/US-004-request-objects.md) |

## Resumen

Permitir que el cliente envíe una URL (`request_uri`) desde la que el servidor de autorización descarga el request object, en lugar de enviarlo entero en el parámetro `request`.

## Problema u oportunidad

En el MVP el request object viaja por valor en la URL del navegador (BR-024), con un máximo de 64 KB (BR-028). Un request object grande, sobre todo si está cifrado, alarga la URL y puede chocar con los límites de navegadores y proxies. Con `request_uri` el cliente publica el request object en su servidor y en la URL solo viaja una referencia corta. También es un requisito de algunos perfiles de OpenID Connect.

## Por qué queda fuera del MVP

Decisión del usuario (2026-11-24): «Solo parámetro request» (BR-024, FR-029).

## Comportamiento propuesto

- (candidato) Cuando una solicitud de autorización incluya `request_uri`, el servidor de autorización deberá descargar el request object desde esa URI y validarlo como un `request` por valor (FR-024 a FR-028), en lugar de redirigir con `request_uri_not_supported`. Modifica FR-029.
- (candidato) Si la `request_uri` no está entre los `request_uris` registrados del cliente en `client-registry`, entonces el servidor de autorización deberá redirigir con el error `invalid_request_uri`.
- (candidato) Si la descarga falla, tarda más de lo permitido o el contenido supera el tamaño máximo, entonces el servidor de autorización deberá redirigir con el error `invalid_request_uri`.
- (candidato) Si una solicitud incluye a la vez `request` y `request_uri`, entonces el servidor de autorización deberá redirigir con el error `invalid_request`.
- (candidato) El servidor de autorización deberá anunciar `request_uri_parameter_supported` igual a `true` y `require_request_uri_registration` en el documento de descubrimiento. Modifica FR-108.

## Dependencias con el MVP

- FR-024 a FR-028 y [US-004](../user-stories/US-004-request-objects.md): la validación del request object se reutiliza tal cual.
- FR-029 y BR-024: se sustituirían.
- FR-108: campos de descubrimiento.
- `client-registry`: tendría que admitir y validar el metadato `request_uris`.

## Impacto y riesgos

- Llamadas salientes a URLs del cliente: riesgo de que el servidor se use para hacer peticiones a direcciones internas, y latencia añadida en el endpoint de autorización.
- Un servidor del cliente caído bloquearía sus autorizaciones; habría que fijar tiempos de espera.
- Hay que alinear el tamaño máximo con el de `request` (64 KB, BR-028).
- El MVP no debe bloquearlo: la validación del request object (FR-024 a FR-028) es independiente de cómo llega. No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se exige que la `request_uri` esté registrada (`require_request_uri_registration`)?
- ¿Qué tiempo de espera y qué tamaño máximo se aplican a la descarga?
- ¿Se puede guardar en caché un request object descargado?
- ¿Basta `request_uri` o conviene, en su lugar, Pushed Authorization Requests (RFC 9126)?

## Criterios de promoción

- Decisión del usuario.
- `client-registry` admite el metadato `request_uris`.
- Medidas definidas contra peticiones a direcciones internas.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-24 | Propuesta: «Solo parámetro request» | Usuario |
