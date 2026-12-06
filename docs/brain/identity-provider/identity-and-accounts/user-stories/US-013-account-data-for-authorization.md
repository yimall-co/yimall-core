# US-013 — Entregar sub, claims y estado a authorization

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-045, FR-046, FR-047, FR-048, BR-016, BR-017, BR-019 |
| Depende de | [US-001](US-001-self-registration.md) |

## Historia

**Como** `authorization`
**quiero** consultar el estado y los claims de una cuenta por su `sub`
**para** emitir tokens con datos correctos y nunca para una cuenta dada de baja.

## Contexto

Responde la OQ-005 de `authorization`. El scope decide qué claims entrega `authorization`; este contexto devuelve todos los que la cuenta tenga (sección 12 del SPEC).

## Criterios de aceptación

```gherkin
# language: es
Característica: Datos de cuenta para authorization

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co", nombre "Ana", apellidos "Gómez", teléfono "+573001234567" y sin alias ni foto

	@FR-045 @BR-017
	Escenario: El sub no cambia
		Cuando la cuenta cambia de correo y de alias
		Entonces su "sub" es el mismo UUID versión 4

	@FR-046 @BR-019
	Escenario: Consulta de una cuenta activa
		Cuando "authorization" consulta el "sub" de "u-42"
		Entonces recibe el estado "activa" y, entre otros, "email", "email_verified", "given_name", "family_name", "name", "birthdate" y "updated_at"
		Y no recibe "preferred_username" ni "picture"

	@FR-046 @BR-019
	Escenario: Consulta de una cuenta desactivada
		Dado "u-42" está "desactivada"
		Cuando "authorization" consulta su "sub"
		Entonces recibe el estado "desactivada"

	@FR-047 @BR-016
	Escenario: El teléfono no se entrega
		Cuando "authorization" consulta el "sub" de "u-42"
		Entonces la respuesta no contiene "phone_number" ni "phone_number_verified"

	@FR-048
	Esquema del escenario: Sin cuenta activa
		Cuando "authorization" consulta el "sub" de una cuenta <caso>
		Entonces recibe que no existe una cuenta activa, sin claims

		Ejemplos:
			| caso        |
			| inexistente |
			| borrada     |
```

## Reglas de negocio aplicadas

- BR-016: el teléfono es solo contacto en E.164: sin verificar, repetible, sin uso para iniciar sesión y sin entrega a clientes.
- BR-017: `sub` UUID versión 4 opaco, inmutable y nunca reutilizado.
- BR-019: las bajas se avisan con reintentos hasta que se confirman, y `authorization` consulta el estado en cada emisión.

## Notas de UX/UI

N/A — interfaz interna sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Consulta de cuenta | `sub` → estado y claims | Sección 12 del SPEC |

## Fuera del alcance de esta historia

- Avisos de baja → [US-014](US-014-account-deactivation-notices.md)
- Entregar el teléfono → [PROP-008](../proposals/PROP-008-phone-scope.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [x] **Estimable** — reglas y límites definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas, inspección, análisis o demostración.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
