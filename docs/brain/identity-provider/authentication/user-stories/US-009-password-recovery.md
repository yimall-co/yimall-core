# US-009 — Recuperar la contraseña

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-11-26; pendiente de OQ-002 para el contenido de la lista local de FR-065) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-032 (recuperación), FR-059, FR-060, FR-061, FR-062, FR-063, FR-064, FR-065, FR-066, FR-067, FR-068, FR-069, FR-091, BR-001, BR-008, BR-010, BR-012, BR-013, BR-027, BR-028, BR-029 |
| Depende de | [US-003](US-003-password-login.md), [US-004](US-004-second-factor.md), [US-006](US-006-session-lifecycle.md), [US-007](US-007-logout.md) |

## Historia

**Como** usuario final que olvidó su contraseña
**quiero** restablecerla con un código enviado a mi correo y, si lo tengo, mi segundo factor
**para** recuperar el acceso a mi cuenta sin ayuda y expulsar a cualquiera que la estuviera usando.

## Contexto

Desde el enlace «¿olvidaste tu contraseña?» el usuario escribe su identificador; el mensaje es el mismo exista o no la cuenta, y solo se envía un código por correo si existe y está activa (BR-012, BR-013; el código sigue BR-008 y cuenta para el límite de 3 envíos cada 15 minutos por cuenta, compartido con el segundo factor y la inscripción, BR-029). Si el usuario tiene factor, se le pide además el segundo factor; si elige el código por correo como segundo factor, se envía otro código distinto del de recuperación y se exigen ambos (BR-027). La nueva contraseña cumple la política de BR-010: de 8 a 64 caracteres, al menos una mayúscula, una minúscula, un número y un símbolo, y no filtrada. La comprobación de filtrada usa la API de contraseñas filtradas (k-anonymity, solo los 5 primeros caracteres hexadecimales del SHA-1) y, si no responde en 2 segundos, la lista local (BR-028). El contenido de esa lista es la OQ-002: el escenario de FR-065 verifica el paso a la lista local, no qué contiene.

Al guardar la contraseña (en `identity-and-accounts`, BR-001) se cierran todas las sesiones de la cuenta con la causa `recuperación de contraseña` y se crea una sesión nueva (BR-013): sin factor, con `acr` `pwd` y `amr` `["pwd"]`; con el segundo factor verificado, con `acr` `mfa` y `amr` `["pwd","otp","mfa"]` (FR-068, BR-029). El aviso de seguridad de cambio de contraseña está en [US-011](US-011-security-notifications.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Recuperación de contraseña

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@trucker.co"
		Y una solicitud pendiente "req-1" del cliente "app-web" creada a las 10:00 UTC

	@FR-059 @BR-012 @BR-013
	Esquema del escenario: Mismo mensaje exista o no la cuenta
		Cuando el usuario envía "<identificador>" en la recuperación
		Entonces se muestra el mismo mensaje de confirmación
		Y <envío>

		Ejemplos:
			| identificador     | envío                                                    |
			| ana@trucker.co    | se envía un código de 6 dígitos a "ana@trucker.co"       |
			| nadie@trucker.co  | no se envía ningún correo                                |

	@FR-032 @FR-059 @BR-008 @BR-012
	Escenario: El límite de envíos no se revela en la recuperación
		Dado "u-42" recibió 3 códigos por correo entre las 10:00 y las 10:05 UTC
		Cuando a las 10:06 UTC el usuario envía "ana@trucker.co" en la recuperación
		Entonces se muestra el mismo mensaje de confirmación
		Y no se envía ningún correo
		Y no se indica ningún tiempo de espera

	@FR-059 @BR-013
	Escenario: Cuenta desactivada no recibe código
		Dado la cuenta "u-7" con correo "luis@trucker.co" está desactivada
		Cuando el usuario envía "luis@trucker.co" en la recuperación
		Entonces se muestra el mismo mensaje de confirmación
		Y no se envía ningún correo

	@FR-060 @BR-013
	Escenario: Con factor se pide el segundo factor tras el código
		Dado "u-42" tiene inscrito un factor TOTP
		Cuando el usuario envía el código de recuperación correcto
		Entonces se muestra la pantalla de segundo factor con sus factores inscritos

	@FR-091 @BR-027
	Escenario: Código por correo como segundo factor en la recuperación
		Dado "u-42" solo tiene inscrito el código por correo
		Y el usuario envió el código de recuperación correcto "118204"
		Cuando elige el código por correo como segundo factor
		Entonces se envía a "ana@trucker.co" un código nuevo distinto de "118204"
		Y el usuario queda verificado solo tras enviar también ese código nuevo

	@FR-061 @BR-010
	Escenario: Se piden la nueva contraseña y sus reglas
		Cuando el usuario queda verificado en la recuperación
		Entonces se pide la nueva contraseña
		Y se muestran sus reglas: de 8 a 64 caracteres, una mayúscula, una minúscula, un número y un símbolo, y no filtrada

	@FR-062 @BR-010
	Esquema del escenario: Contraseña que no cumple la política
		Dado el usuario quedó verificado en la recuperación
		Cuando envía la nueva contraseña "<contraseña>"
		Entonces se rechaza indicando que <regla>

		Ejemplos:
			| contraseña                                                         | regla                          |
			| Ab1#xyz                                                            | tiene menos de 8 caracteres    |
			| Ab1#aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  | tiene más de 64 caracteres     |
			| camion#2026                                                        | falta una mayúscula            |
			| CAMION#2026                                                        | falta una minúscula            |
			| Camion#ruta                                                        | falta un número                |
			| Camion2026                                                         | falta un símbolo               |

	@FR-063 @BR-010
	Escenario: Contraseña filtrada
		Dado la API de contraseñas filtradas indica que "Password1!" está filtrada
		Cuando el usuario envía la nueva contraseña "Password1!"
		Entonces se rechaza por ser una contraseña filtrada

	@FR-064 @BR-010
	Escenario: Solo se envía el prefijo del hash
		Cuando se comprueba si "Camion#2026" está filtrada
		Entonces a la API de contraseñas filtradas solo se envían los 5 primeros caracteres hexadecimales de su SHA-1

	@FR-065 @BR-028
	Escenario: La API no responde en 2 segundos y se usa la lista local
		Dado la API de contraseñas filtradas no responde durante 2 segundos
		Cuando se comprueba si "Camion#2026" está filtrada
		Entonces la contraseña se comprueba contra la lista local

	@FR-066 @BR-001
	Escenario: La contraseña válida se guarda en identity-and-accounts
		Cuando el usuario envía la nueva contraseña "Camion#2027" que cumple la política y no está filtrada
		Entonces se pide a "identity-and-accounts" que la guarde

	@FR-067 @BR-013
	Escenario: Se cierran todas las sesiones de la cuenta
		Dado "u-42" tiene la sesión "s-1" en el navegador A y "s-2" en el navegador B
		Cuando "identity-and-accounts" confirma la nueva contraseña
		Entonces "s-1" y "s-2" quedan cerradas con la causa "recuperación de contraseña"

	@FR-068 @BR-013 @BR-029
	Esquema del escenario: Sesión nueva con el acr de los factores verificados y continuación del flujo
		Dado <factor>
		Cuando se cerraron las sesiones tras confirmar la nueva contraseña a las 10:06 UTC
		Entonces se crea una sesión nueva con "acr=<acr>" y "amr=<amr>"
		Y como "req-1" sigue vigente se devuelve el resultado a "authorization"

		Ejemplos:
			| factor                                                                 | acr | amr                         |
			| "u-42" no tiene factor                                                 | pwd | [\"pwd\"]                   |
			| "u-42" tiene inscrito un factor TOTP y lo verificó en la recuperación  | mfa | [\"pwd\",\"otp\",\"mfa\"] |

	@FR-069 @BR-013
	Escenario: La solicitud pendiente expiró al terminar la recuperación
		Cuando se cerraron las sesiones tras confirmar la nueva contraseña a las 10:12 UTC
		Entonces se crea una sesión nueva
		Y se muestra una página que confirma el cambio de contraseña e invita a volver a la aplicación
		Y no se devuelve ningún resultado a "authorization"
```

## Reglas de negocio aplicadas

- BR-001: `identity-and-accounts` guarda la nueva contraseña.
- BR-010: política de contraseñas y comprobación de filtradas (API y lista local).
- BR-012: mismo mensaje exista o no la cuenta.
- BR-013: código por correo más segundo factor; al restablecer se cierran todas las sesiones y se crea una nueva.
- BR-027: código por correo como segundo factor → código nuevo distinto del de recuperación.
- BR-028: la API de contraseñas filtradas se espera 2 segundos como máximo.
- BR-008: el código de recuperación cuenta para el máximo de 3 envíos cada 15 minutos por cuenta; el rechazo del envío por ese límite se verifica en [US-004](US-004-second-factor.md) (FR-032).
- BR-029: el límite de 3 códigos es uno solo para todos los propósitos; tras la recuperación el `acr` refleja los factores verificados.

## Notas de UX/UI

Pantalla «Recuperación de contraseña» (sección 9 del SPEC): identificador → código por correo → segundo factor (si tiene) → nueva contraseña con las reglas visibles. Página de confirmación del cambio cuando la solicitud pendiente expiró (FR-069).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Código de recuperación | BR-008 (propósito recuperación) | Sección 12 del SPEC |
| Nueva contraseña | 8–64 caracteres; mayúscula, minúscula, número, símbolo; no filtrada | BR-010 |
| API de contraseñas filtradas | prefijo de 5 caracteres hexadecimales del SHA-1; espera ≤ 2 s | Have I Been Pwned |
| Lista local | contenido, origen y actualización: OQ-002 | Respaldo de la API |
| Aviso a `authorization` | `sid` y causa `recuperación de contraseña` | FR-052 |

## Fuera del alcance de esta historia

- Aviso de seguridad de cambio de contraseña → [US-011](US-011-security-notifications.md)
- Bloqueo por fallos de códigos → [US-010](US-010-failed-attempts-lockout.md)
- Cambio de contraseña con sesión iniciada (sin recuperación) → no está en el SPEC

## Preguntas abiertas

- OQ-002: contenido, origen y actualización de la lista local de contraseñas filtradas. Bloquea solo el contenido que usa FR-065; el paso a la lista local tras 2 segundos sí se puede verificar.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — el usuario recupera el acceso sin ayuda.
- [x] **Estimable** — pasos y reglas definidos.
- [ ] **Pequeña** — es la historia más grande del contexto; si no cabe en una iteración, dividir por pasos del flujo (verificación / nueva contraseña y cierre de sesiones).
- [ ] **Comprobable** — FR-065 solo es comprobable en su parte de respaldo hasta resolver OQ-002.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-002 bloquea solo el contenido de la lista local de FR-065).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
