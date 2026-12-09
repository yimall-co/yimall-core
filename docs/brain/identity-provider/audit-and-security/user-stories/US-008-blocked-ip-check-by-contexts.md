# US-008 — Consulta «¿IP bloqueada?» y respuesta 429 en los puntos de entrada

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-025, FR-028, FR-029, BR-009 |
| Depende de | US-003 |

## Historia

**Como** administrador
**quiero** que una IP bloqueada no pueda iniciar sesión, pedir tokens ni registrar clientes en ningún contexto mientras dure el bloqueo
**para** que el ataque se detenga en todos los puntos de entrada a la vez, sin que una caída del servicio de seguridad deje sin servicio al Identity Provider.

## Contexto

`authentication` (endpoints de inicio de sesión del usuario final), `authorization` (token endpoint) y `client-registry` (registro dinámico) preguntan «¿IP bloqueada?» en cada petición. El servicio de seguridad responde `bloqueada` con los segundos restantes o `no_bloqueada` (FR-025). Con `bloqueada`, el contexto responde 429 con `Retry-After` igual a esos segundos sin procesar la petición (FR-028). Si la consulta no responde en 2 segundos o falla, el contexto atiende la petición y registra el fallo en su log (FR-029). Las partes de FR-028 y FR-029 las implementa cada contexto (sección 16 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: ¿IP bloqueada? y respuesta 429

	@FR-025 @BR-009
	Esquema del escenario: Respuesta de la consulta
		Dado que la IP "203.0.113.7" <situación>
		Cuando "authentication" consulta "¿IP bloqueada?" para "203.0.113.7"
		Entonces la respuesta es <respuesta>

		Ejemplos:
			| situación                                     | respuesta                          |
			| tiene un bloqueo que expira en 1200 segundos  | "bloqueada" con 1200 segundos      |
			| no tiene bloqueo                              | "no_bloqueada"                     |
			| tuvo un bloqueo que ya expiró                 | "no_bloqueada"                     |
			| tuvo un bloqueo que el administrador terminó  | "no_bloqueada"                     |

	@FR-028 @BR-009
	Esquema del escenario: Los puntos de entrada rechazan la IP bloqueada
		Dado que "203.0.113.7" tiene un bloqueo que expira en 1200 segundos
		Cuando llega desde "203.0.113.7" una petición a <endpoint>
		Entonces la respuesta tiene código 429 y la cabecera "Retry-After: 1200"
		Y la petición no se procesa

		Ejemplos:
			| endpoint                                        |
			| el inicio de sesión del usuario final           |
			| el token endpoint                               |
			| el registro dinámico de clientes                |

	@FR-028
	Escenario: Otra IP no se ve afectada
		Dado que "203.0.113.7" está bloqueada
		Cuando llega desde "198.51.100.4" una petición al token endpoint
		Entonces la petición se procesa normalmente

	@FR-029 @BR-009
	Esquema del escenario: Falla abierta
		Dado que la consulta "¿IP bloqueada?" <fallo>
		Cuando llega desde "203.0.113.7" una petición al inicio de sesión del usuario final
		Entonces la petición se procesa como si la IP no estuviera bloqueada
		Y "authentication" registra en su log el fallo de la consulta

		Ejemplos:
			| fallo                          |
			| no responde en 2 segundos      |
			| devuelve un error              |
```

## Reglas de negocio aplicadas

- BR-009: endpoints protegidos, 429 con `Retry-After`, consulta síncrona de 2 segundos con falla abierta.

## Notas de UX/UI

N/A — respuesta HTTP sin pantalla propia.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| «¿IP bloqueada?» | entrada: IP; salida: `bloqueada` + segundos \| `no_bloqueada` | FR-025 |
| Respuesta del punto de entrada | 429 + `Retry-After` en segundos | FR-028; RFC 6585, sección 4; RFC 9110, sección 10.2.3 |

## Fuera del alcance de esta historia

- Listado y desbloqueo → [US-009](US-009-admin-blocked-ip-list-and-unblock.md)
- Límites globales de peticiones → [PROP-002](../proposals/PROP-002-global-rate-limits.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita bloqueos creados por US-003.
- [x] **Negociable** — describe el contrato, no la implementación.
- [x] **Valiosa** — el bloqueo surte efecto en todo el Identity Provider.
- [x] **Estimable** — contrato y espera definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [ ] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
