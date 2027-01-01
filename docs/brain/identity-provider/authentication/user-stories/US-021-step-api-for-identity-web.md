# US-021 — Entregar los pasos de acceso a identity-web

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-111, FR-112, FR-113, BR-021 |
| Depende de | [US-001](US-001-authorization-contract.md) a [US-010](US-010-failed-attempts-lockout.md), [US-016](US-016-self-registration-handoff.md) |

## Historia

**Como** usuario final
**quiero** que la interfaz reciba del servicio cada paso que me toca
**para** iniciar sesión en una interfaz que mejora sin cambiar las reglas de seguridad.

## Contexto

Las rutas `/authn/*` ya responden en JSON los pasos del inicio de sesión, el segundo factor, la inscripción, la recuperación y el cierre de sesión. Esta historia las convierte en el contrato de `identity-web`: hay que comprobar que cada dato de las pantallas HTML esté también en la API y, al final, retirar esas pantallas.

## Criterios de aceptación

```gherkin
# language: es
Característica: API de pasos de acceso

	@FR-111 @BR-021
	Escenario: Paso vigente
		Dada la solicitud pendiente "req-1" sin sesión en el navegador
		Cuando "identity-web" consulta su paso
		Entonces la respuesta JSON indica "login" y el correo sugerido, si lo hay

	@FR-111
	Escenario: Dirección de retorno
		Cuando el usuario completa el último paso de "req-1"
		Entonces la respuesta trae la dirección de retorno a "authorization"
		Y la cookie de sesión

	@FR-111
	Escenario: Los datos de cada pantalla están en la API
		Cuando se comparan los datos de las pantallas HTML con las respuestas JSON de los mismos pasos
		Entonces ninguna pantalla muestra un dato que falte en la API

	@FR-112
	Escenario: Solicitud expirada
		Dada una solicitud expirada
		Cuando "identity-web" consulta su paso
		Entonces recibe un error de API de solicitud no disponible

	@FR-112
	Escenario: Sin revelar cuentas
		Cuando se envían credenciales de un correo sin cuenta y de uno con contraseña incorrecta
		Entonces las dos respuestas son iguales

	@FR-112
	Escenario: Dependencia caída
		Dado que "identity-and-accounts" no responde en 2 segundos
		Cuando se envían credenciales
		Entonces la respuesta indica servicio no disponible
		Y nadie queda autenticado

	@FR-113
	Escenario: Retiro del HTML
		Dado el retiro aprobado
		Cuando se pide una pantalla anterior directamente al servicio
		Entonces no responde HTML
		Y la API sigue funcionando
```

## Reglas de negocio aplicadas

- BR-021: `identity-web` muestra; este contexto decide.
- BR-012: los errores no revelan si una cuenta existe.

## Notas de UX/UI

N/A — es una interfaz entre sistemas; las pantallas son de [`identity-web`](../../../identity-web/SPEC.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Pasos | JSON | rutas `/authn/*` actuales |
| Errores | `{error, error_description}` | BR-019 de `authorization` |

## Fuera del alcance de esta historia

- Mostrar las pantallas → `identity-web`
- Re-aceptación de términos → [US-017](US-017-terms-re-acceptance.md)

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
