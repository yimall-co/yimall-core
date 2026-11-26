# PROP-001 — Aviso de cierre de sesión a los demás clientes

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Ítem fuera del alcance del SPEC — 2026-11-24 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-098, FR-099, FR-100, FR-101, FR-102, FR-103, FR-104, BR-015 |
| Historias relacionadas | [US-016](../user-stories/US-016-rp-initiated-logout.md) |

## Resumen

Avisar a los demás clientes en los que el usuario tiene la sesión abierta cuando cierra sesión, usando OpenID Connect Front-Channel Logout 1.0 (a través del navegador) y Back-Channel Logout 1.0 (de servidor a servidor).

## Problema u oportunidad

En el MVP, cerrar sesión cierra la sesión del Identity Provider y revoca los tokens emitidos en ella (FR-101, FR-102, BR-015), pero los demás clientes no se enteran: siguen mostrando al usuario como conectado en sus propias sesiones de aplicación hasta que intentan usar un token o refrescarlo. Con el aviso, el usuario final cierra sesión una vez y todas las aplicaciones de Trucker y de terceros cierran la suya, lo que reduce el riesgo en equipos compartidos.

## Por qué queda fuera del MVP

Decisión del usuario (2026-11-24): «No, fuera del MVP».

## Comportamiento propuesto

- (candidato) Cuando el cierre de sesión proceda, el servidor de autorización deberá mostrar al navegador una página que cargue el `frontchannel_logout_uri` registrado de cada cliente que recibió tokens en esa sesión, con `iss` y `sid` si el cliente lo pidió.
- (candidato) Cuando el cierre de sesión proceda, el servidor de autorización deberá enviar por POST un logout token (JWT firmado por `key-management`) al `backchannel_logout_uri` registrado de cada cliente que recibió tokens en esa sesión.
- (candidato) Donde un cliente registró `frontchannel_logout_session_required` o `backchannel_logout_session_required`, el servidor de autorización deberá incluir el claim `sid` en los ID tokens de ese cliente.
- (candidato) El servidor de autorización deberá anunciar en el documento de descubrimiento `frontchannel_logout_supported`, `frontchannel_logout_session_supported`, `backchannel_logout_supported` y `backchannel_logout_session_supported`.

## Dependencias con el MVP

- FR-098 a FR-104 y [US-016](../user-stories/US-016-rp-initiated-logout.md): el aviso se dispara cuando el cierre de sesión procede.
- FR-102 y BR-015: identificar los clientes con tokens emitidos en la sesión.
- FR-077 y FR-108: contenido y firma del ID token y campos de descubrimiento, que se ampliarían.
- `client-registry`: tendría que admitir los metadatos `frontchannel_logout_uri`, `backchannel_logout_uri` y sus variantes `_session_required`.
- `key-management`: firma del logout token.

## Impacto y riesgos

- Modifica FR-076 (claims del ID token, añadiendo `sid`) y FR-108 (campos de descubrimiento).
- Back-Channel Logout añade llamadas salientes a servidores de terceros: tiempos de espera, reintentos y riesgo de que el servidor se use para hacer peticiones a direcciones internas.
- Front-Channel Logout depende de iframes de terceros, que los navegadores bloquean cada vez más por las restricciones de cookies.
- El MVP no debe bloquearlo: la sesión de cada token se guarda (sección 12 del SPEC), lo que permite saber a qué clientes avisar. No se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se implementan ambos mecanismos o solo Back-Channel?
- ¿Cuántos reintentos y con qué tiempo de espera se envía el logout token, y qué pasa si el cliente no responde?
- ¿Se avisa también cuando el cierre de sesión lo provoca la suspensión del cliente o la baja de la cuenta?

## Criterios de promoción

- Decisión del usuario.
- Contrato con `authentication` para el cierre de sesión resuelto (OQ-001).
- `client-registry` admite los metadatos de logout de los clientes.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-24 | Propuesta: «No, fuera del MVP» | Usuario |
