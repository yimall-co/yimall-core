# ADR-006: Separar la interfaz de identidad del motor OIDC y servirlos en un mismo origen

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2027-01-01 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | [ADR-001](ADR-001-use-rust-for-backend-services.md), [IDW-ADR-001](identity-web/IDW-ADR-001-use-react-with-vite-as-static-files.md), [SPEC de identity-web](../brain/identity-web/SPEC.md), [SPEC de audit-and-security](../brain/identity-provider/audit-and-security/SPEC.md) (FR-088 a FR-090, BR-029) |

## Contexto

El `identity-provider` mezcla hoy dos responsabilidades en el mismo binario: el motor de OAuth 2.0 y OpenID Connect, y las pantallas HTML del inicio de sesión, el consentimiento y «Mi cuenta». Las pantallas funcionan sin JavaScript (BR-021 de `authentication`) y solo cambian cuando se publica una versión nueva del motor.

Para el inicio de sesión, el segundo factor, la recuperación, el cierre de sesión y el autorregistro ya existe una API JSON que responde el siguiente paso. El consentimiento y «Mi cuenta» todavía no la tienen.

Es una ADR global porque obliga a dos aplicaciones (`identity-provider` e `identity-web`) y a la forma de desplegarlas.

### Impulsores de la decisión

- Evolucionar la experiencia de identidad sin publicar de nuevo el motor.
- Que la interfaz nunca decida quién es el usuario ni maneje tokens.
- Conservar las cookies `__Host-`, que quedan atadas a un solo host, y la comprobación de `Origin`.
- No debilitar los límites ni los bloqueos por IP.

## Opciones consideradas

### Opción 1: mantener las pantallas dentro del motor (situación actual)

- Ventajas: una sola pieza que desplegar; sin JavaScript; menor superficie de ataque.
- Desventajas: interfaz limitada y atada a la versión del motor; no comparte componentes con el portal.
- Resultado: descartada (Usuario, 2027-01-01).

### Opción 2: interfaz separada en el mismo origen, detrás de un proxy inverso

- Ventajas: las cookies y la protección CSRF se conservan; no hace falta CORS; se puede migrar ruta por ruta.
- Desventajas: añade un proxy que operar; el motor deja de ver la IP del cliente en el socket.
- Resultado: elegida (Usuario, 2027-01-01).

### Opción 3: interfaz separada en otro subdominio

- Ventajas: los despliegues no comparten host.
- Desventajas: exige CORS con credenciales y aceptar un segundo origen en la comprobación de `Origin`.
- Resultado: descartada (Usuario, 2027-01-01).

## Decisión

Separaremos la interfaz de identidad en una aplicación propia, **`identity-web`**, y el `identity-provider` quedará como motor con API. Un proxy inverso **Caddy** publicará ambos en **un mismo origen**, el del emisor (`IDP_ISSUER`), y servirá los archivos estáticos de la interfaz.

El navegador habla directamente con la API del motor. No hay un servidor intermedio de la interfaz que reciba contraseñas, códigos o cookies.

| Rutas | Destino |
| --- | --- |
| `/signin/*`, `/consent/requests/*`, `/account` y `/account/*`, salvo `/account/callback` | `identity-web` |
| `/account/callback` y todas las demás (`/authorize`, `/token`, `/authn/*`, `/accounts/*`, `/admin/*`, descubrimiento, etc.) | `identity-provider` |

La página de error de `authorization` (BR-020 de ese contexto) sigue en el motor: debe poder mostrarse aunque la interfaz no esté disponible.

## Consecuencias

### Positivas

- La interfaz y el motor se publican por separado.
- Las cookies de sesión y la protección CSRF no cambian de modelo.
- Abre la puerta a las passkeys, que exigen JavaScript.

### Negativas / compromisos

- El inicio de sesión depende de tres piezas: proxy, interfaz y motor.
- La API entre la interfaz y el motor pasa a ser un contrato que hay que mantener compatible.
- Las pantallas de identidad dejan de funcionar sin JavaScript.

### Riesgos

- Detrás del proxy todas las peticiones llegan desde la misma IP, y la detección «una IP, muchas cuentas» bloquearía el inicio de sesión de todos durante 1 hora → **Mitigación**: el motor toma la IP del cliente de una cabecera, solo si la conexión viene de un proxy de confianza configurado (FR-088 a FR-090 de `audit-and-security`). Es requisito previo a poner el proxy en producción.
- Un cliente puede falsificar la cabecera de IP → **Mitigación**: el proxy sobrescribe la cabecera y el motor no es alcanzable desde internet sin pasar por él.
- La interfaz y el motor pueden quedar en versiones incompatibles → **Mitigación**: los cambios de la API son aditivos; los incompatibles se publican primero en el motor sin retirar lo anterior.

## Cumplimiento

- `identity-web` y el `identity-provider` se publican en el mismo origen; no se habilita CORS entre ellos.
- Ningún servidor de `identity-web` recibe contraseñas, códigos ni cookies.
- El `identity-provider` no acepta conexiones desde internet sin pasar por el proxy.
- El motor solo lee la IP de la cabecera cuando la conexión viene de un proxy de confianza.
- Al cerrar la migración, el único HTML del motor es la página de error.
- Se verifica mediante revisión humana de cambios y las pruebas de US-024 de `audit-and-security`.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

| Acción | Responsable | Estado |
| --- | --- | --- |
| Definir la infraestructura donde se publican el proxy y el motor | `briancastro-bc` | abierto |
| Definir el dominio de producción del emisor | `briancastro-bc` | abierto |
| Revisar y aceptar o rechazar esta ADR | `briancastro-bc` | cerrado |

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2027-01-01 | Propuesta inicial |
| 0.2 | 2027-01-01 | Aceptación por `briancastro-bc`; las preguntas abiertas, que no cambian la decisión, pasan a puntos de acción |
