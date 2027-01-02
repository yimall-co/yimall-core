# US-014 — Entregar el consentimiento a identity-web

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-058, FR-059, FR-060, FR-061, BR-020 |
| Depende de | [US-004](US-004-consent-screen.md), [US-005](US-005-accept-or-reject-consent.md) |

## Historia

**Como** usuario final
**quiero** que la interfaz reciba lo que pide una aplicación y envíe mi decisión
**para** decidir qué comparto con las mismas garantías de siempre.

## Contexto

El consentimiento solo existe hoy como pantalla HTML. Los casos de uso no cambian: se exponen por una API que usa la sesión del navegador. El `sub` mostrado viaja con la decisión para rechazar la de otro usuario que haya entrado entretanto.

## Criterios de aceptación

```gherkin
# language: es
Característica: API de consentimiento

	@FR-058 @BR-020
	Escenario: Leer lo que falta aceptar
		Dado el cliente de terceros "app-rutas" y la solicitud "req-1" con "openid profile"
		Cuando "identity-web" pide "req-1"
		Entonces recibe el nombre, el logo, los enlaces del cliente y la descripción de cada permiso

	@FR-058
	Escenario: Ya hay un resultado
		Dado que "req-1" ya tiene un resultado
		Cuando "identity-web" la pide
		Entonces recibe la dirección de retorno

	@FR-059
	Escenario: Aceptar
		Cuando "identity-web" envía la aceptación de "req-1"
		Entonces se guarda la concesión
		Y recibe la dirección de retorno

	@FR-059
	Escenario: Rechazar
		Cuando "identity-web" envía el rechazo de "req-1"
		Entonces la concesión no cambia
		Y recibe la dirección de retorno

	@FR-060
	Escenario: Otro usuario
		Dado que el navegador cambió de usuario después de mostrar "req-1"
		Cuando llega la decisión
		Entonces se responde el error genérico
		Y no se guarda nada

	@FR-060
	Escenario: Misma respuesta para toda causa
		Cuando se pide una solicitud expirada y una de un cliente inactivo
		Entonces las dos respuestas son iguales
		Y el log distingue la causa

	@FR-060
	Escenario: Dependencia caída
		Dado que "client-registry" no responde en 2 segundos
		Cuando se pide "req-1"
		Entonces la respuesta es 503 "temporarily_unavailable"

	@FR-061
	Escenario: Retiro del HTML
		Dado el retiro aprobado
		Cuando se pide la pantalla anterior directamente al servicio
		Entonces no responde HTML
```

## Reglas de negocio aplicadas

- BR-020: la pantalla es de `identity-web`; la API usa la sesión del navegador.
- BR-014: la vuelta a `authorization` no cambia.

## Notas de UX/UI

N/A — es una interfaz entre sistemas; las pantallas son de [`identity-web`](../../../identity-web/SPEC.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Solicitud pendiente | id opaco | FR-058 |
| Decisión | aceptar o rechazar, con el `sub` mostrado | `Origin` y token CSRF (NFR-007) |

## Fuera del alcance de esta historia

- Mostrar la pantalla → `identity-web`
- Listar y retirar accesos → [US-006](US-006-end-user-grant-management.md)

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
