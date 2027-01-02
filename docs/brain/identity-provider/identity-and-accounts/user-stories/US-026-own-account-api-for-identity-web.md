# US-026 — Entregar «Mi cuenta» a identity-web

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-136, FR-137, FR-138, FR-139, FR-140, FR-141, FR-142, FR-143, FR-144, BR-036 |
| Depende de | [US-006](US-006-view-and-edit-profile.md) a [US-009](US-009-delete-and-restore-own-account.md) |

## Historia

**Como** usuario final
**quiero** que la interfaz lea y cambie mi cuenta por mí, sin recibir mis tokens
**para** administrar mis datos en la misma interfaz donde inicio sesión.

## Contexto

«Mi cuenta» funciona hoy como páginas HTML sobre casos de uso que no cambian. El servicio sigue siendo el cliente OpenID Connect: hace el intercambio y guarda el access token en una cookie que JavaScript no puede leer.

## Criterios de aceptación

```gherkin
# language: es
Característica: API de la cuenta propia

	@FR-136 @BR-036
	Escenario: Leer la cuenta
		Dada una sesión de «Mi cuenta» de "ana@example.com"
		Cuando "identity-web" pide los datos
		Entonces recibe solo los de esa cuenta
		Y la respuesta no contiene ningún token

	@FR-136
	Escenario: Cambiar el perfil
		Cuando envía el alias "ana.r" válido
		Entonces la cuenta lo guarda y la respuesta lo devuelve

	@FR-137
	Escenario: Sin token CSRF
		Cuando llega un cambio sin un token CSRF válido
		Entonces se rechaza
		Y la cuenta no cambia

	@FR-138
	Escenario: Volver a la pantalla de destino
		Cuando el navegador abre el inicio con el destino "/account/email"
		Entonces al terminar el flujo vuelve a "/account/email"

	@FR-138
	Escenario: Destino fuera de la lista
		Cuando el navegador abre el inicio con el destino "https://otro.example"
		Entonces al terminar el flujo vuelve a "/account"

	@FR-139
	Escenario: Sesión vencida
		Dado un access token vencido
		Cuando se piden los datos
		Entonces la respuesta es 401 "unauthenticated"

	@FR-140
	Escenario: Autenticación antigua
		Dado un "auth_time" de hace 301 segundos
		Cuando se pide cambiar la contraseña
		Entonces la respuesta es 401 "insufficient_user_authentication"
		Y la contraseña no cambia

	@FR-141
	Escenario: Cancelar el borrado sin sesión
		Dado un código de cancelación válido y ninguna sesión
		Cuando se envía con la confirmación
		Entonces la cuenta se recupera

	@FR-142
	Escenario: Términos vigentes
		Cuando se piden los términos sin sesión
		Entonces se reciben las versiones vigentes y sus URL

	@FR-143
	Escenario: Retiro del HTML
		Dado el retiro aprobado
		Cuando se pide una página anterior directamente al servicio
		Entonces no responde HTML
		Y el retorno del flujo sigue funcionando

	@FR-144
	Escenario: Abrir la raíz del emisor
		Cuando el navegador abre "/", con o sin sesión
		Entonces el servicio lo lleva a "/account"
```

## Reglas de negocio aplicadas

- BR-036: JavaScript nunca recibe un token.
- BR-035: la sesión vale lo que su access token.
- BR-011: una operación sensible exige autenticación de 5 minutos o menos.

## Notas de UX/UI

N/A — es una interfaz entre sistemas; las pantallas son de [`identity-web`](../../../identity-web/SPEC.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Sesión | cookie `__Host-`, `HttpOnly` | ya existe |
| Destino | lista cerrada de pantallas de cuenta | FR-138 |
| Datos del perfil | sección 12 del SPEC | — |

## Fuera del alcance de esta historia

- Mostrar las pantallas → `identity-web`
- Foto de perfil → [US-005](US-005-profile-picture.md)
- Autorregistro: su API ya existe → [US-001](US-001-self-registration.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — dependencias listadas.
- [x] **Negociable** — describe la necesidad; los nombres de las rutas se fijan en el diseño.
- [x] **Valiosa** — entrega valor al actor.
- [x] **Estimable** — los casos de uso ya existen; cambia la forma de exponerlos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — todos los criterios se pueden verificar.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
