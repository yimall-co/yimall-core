# PROP-004 — CIBA e inicio de sesión entre dispositivos por QR

| Campo | Valor |
|---|---|
| Estado | propuesta |
| Origen | Entrevista del SPEC, 2026-11-26 |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos relacionados | FR-077 a FR-084, BR-018 |
| Historias relacionadas | [US-012](../user-stories/US-012-device-verification-page.md) |

## Resumen

Añadir otros flujos entre dispositivos además de la verificación de dispositivo RFC 8628 del MVP: OpenID Connect CIBA (Client-Initiated Backchannel Authentication, en el que el cliente pide la autenticación y el usuario la aprueba en otro dispositivo) y el inicio de sesión escaneando un código QR con un dispositivo donde ya hay sesión.

## Problema u oportunidad

En el MVP, un dispositivo sin navegador cómodo solo se conecta escribiendo el `user_code` en la página de verificación (US-012). CIBA permitiría, por ejemplo, que un operador inicie una acción y el usuario la apruebe desde su móvil; el QR evitaría teclear el código. Ambos mejoran la experiencia en TV, terminales y puntos de atención.

## Por qué queda fuera del MVP

Decisión del usuario durante la entrevista del SPEC (2026-11-26): fuera del MVP.

## Comportamiento propuesto

- (candidato) Cuando un cliente autorizado inicia una solicitud CIBA para un usuario, el servicio de autenticación deberá pedir la aprobación del usuario en un dispositivo donde tenga sesión, mostrando el cliente y lo que se pide.
- (candidato) Cuando el usuario escanea un código QR de inicio de sesión desde un dispositivo con sesión válida, el servicio de autenticación deberá mostrar una confirmación con el nombre del cliente y los scopes, con «rechazar» destacado.
- (candidato) Los flujos entre dispositivos deberán aplicar las mitigaciones de [RFC 10027](https://www.rfc-editor.org/rfc/rfc10027) (BCP de flujos entre dispositivos, agosto de 2026) frente al phishing por consentimiento ilícito.

## Dependencias con el MVP

- FR-077 a FR-084 y [US-012](../user-stories/US-012-device-verification-page.md): página de verificación y su confirmación, que estos flujos ampliarían.
- OQ-005: la parte de `authorization` del flujo de dispositivo.
- `authorization`: CIBA requiere un endpoint de autenticación por canal trasero y su grant propio.

## Impacto y riesgos

- RFC 10027 describe los flujos entre dispositivos como objetivo frecuente de phishing; el QR, en particular, puede usarse para que el usuario apruebe una sesión ajena.
- CIBA exige un canal para avisar al usuario (notificación o similar) que hoy no existe.
- El MVP no debe bloquearlo; no se implementa nada de esta propuesta en el MVP.

## Preguntas abiertas

- ¿Se necesitan ambos (CIBA y QR) o solo uno?
- ¿Por qué canal se avisa al usuario en CIBA?
- ¿Qué mitigaciones concretas de RFC 10027 se exigen a cada flujo?
- ¿Quién atiende cada parte del flujo, `authorization` o este contexto?

## Criterios de promoción

- Decisión del usuario.
- OQ-005 resuelta y [US-012](../user-stories/US-012-device-verification-page.md) entregada.

## Registro de decisiones

| Fecha | Decisión | Por |
|---|---|---|
| 2026-11-26 | Propuesta: fuera del MVP | Usuario |
