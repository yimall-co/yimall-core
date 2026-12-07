# US-009 — Avisos de ciclo de vida de clientes

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-040, FR-041, FR-042, FR-051, FR-052 |
| Depende de | US-006 |

## Historia

**Como** usuario final
**quiero** que las concesiones que di a un cliente se revoquen si el cliente se revoca y se recorten si cambia lo que tiene registrado
**para** que una aplicación dada de baja o con menos permisos no conserve acceso a mi cuenta.

## Contexto

`client-registry` avisa la revocación de un cliente y el cambio de su nivel de confianza (FR-082 de `client-registry`), con reintentos hasta confirmarse. Reglas de BR-008: un cliente revocado pierde todas sus concesiones mediante el mecanismo de revocación de US-006 (FR-035, con causa cliente revocado), lo que avisa a `authorization` para revocar los tokens de cada par; un cliente suspendido conserva sus concesiones; un cambio de nivel de confianza recorta cada concesión a los scopes que el cliente sigue teniendo registrados. Un aviso repetido se confirma sin reaplicarlo (FR-043, cubierto en US-008). Que un cliente suspendido no reciba consentimiento lo cubren FR-007 (US-001) y FR-022 (US-004).

Cambio exigido en `client-registry` (sección 16 del SPEC): avisar a `consent-and-grants` la revocación y el cambio de nivel de confianza de un cliente, con reintentos hasta confirmarse.

## Criterios de aceptación

```gherkin
# language: es
Característica: Avisos de ciclo de vida de clientes

	Antecedentes:
		Dado el cliente "app-fletes" de nivel "tercero" con scopes registrados "openid profile email"
		Y la concesión de "7f3c…" para "app-fletes" con scopes "openid profile email"
		Y la concesión de "a91d…" para "app-fletes" con scopes "openid profile"
		Y la concesión de "7f3c…" para "app-mapas" con scopes "openid"

	@FR-040
	Escenario: Cliente revocado revoca todas sus concesiones
		Cuando "client-registry" avisa que "app-fletes" pasó a revocado
		Entonces no queda ninguna concesión para "app-fletes"
		Y "authorization" recibe avisos para revocar los tokens de ("7f3c…", "app-fletes") y de ("a91d…", "app-fletes") con la causa cliente revocado
		Y la concesión de "7f3c…" para "app-mapas" no cambia
		Y el aviso de "client-registry" se confirma

	@FR-041
	Escenario: Cliente suspendido conserva sus concesiones
		Dado que "app-fletes" está suspendido
		Cuando pasa el tiempo sin otros avisos
		Entonces las concesiones de "7f3c…" y "a91d…" para "app-fletes" no cambian

	@FR-042
	Escenario: Cambio de nivel de confianza recorta las concesiones
		Dado que "app-fletes" cambió de nivel de confianza y ahora solo tiene registrados "openid profile"
		Cuando "client-registry" avisa el cambio de nivel de confianza de "app-fletes"
		Entonces la concesión de "7f3c…" para "app-fletes" queda con "openid profile"
		Y la concesión de "a91d…" para "app-fletes" sigue con "openid profile"
		Y el aviso se confirma

	@FR-042
	Escenario: El recorte no modifica los claims
		Dado que la concesión de "7f3c…" para "app-fletes" contiene scopes "openid profile email" y el claim "phone_number"
		Y "app-fletes" ahora solo tiene registrados "openid profile"
		Cuando "client-registry" avisa el cambio de nivel de confianza de "app-fletes"
		Entonces la concesión queda con scopes "openid profile" y conserva el claim "phone_number"

	@FR-052
	Escenario: Una concesión que queda sin scopes tras el recorte se elimina
		Dado que la concesión de "7f3c…" para "app-fletes" contiene solo el scope "email"
		Y "app-fletes" ya no tiene registrado "email"
		Cuando "client-registry" avisa el cambio de nivel de confianza de "app-fletes"
		Entonces "7f3c…" ya no tiene concesión para "app-fletes"
		Y el aviso se confirma

	@FR-051
	Escenario: Un cliente que pasa a propio conserva sus concesiones
		Dado que la concesión de "7f3c…" para "app-fletes" contiene "openid profile"
		Cuando "client-registry" avisa que "app-fletes" pasó a nivel "propio"
		Entonces la concesión de "7f3c…" para "app-fletes" sigue con "openid profile"
		Y el aviso se confirma

	@FR-040
	Escenario: Aviso repetido de cliente revocado
		Dado que ya se aplicó el aviso de que "app-fletes" pasó a revocado
		Cuando "client-registry" repite ese aviso
		Entonces el aviso se confirma
		Y no se envían nuevos avisos de revocación a "authorization"
```

## Reglas de negocio aplicadas

- BR-008 (definida en el SPEC; trazada a US-001): cliente revocado pierde sus concesiones; suspendido las conserva; un cambio de nivel de confianza las recorta a los scopes registrados vigentes, sin tocar los claims, y elimina las que queden sin scopes; pasar a `propio` las conserva.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de cliente revocado (entrada) | `client_id` | Se confirma al aplicarse |
| Aviso de cambio de nivel de confianza (entrada) | `client_id`; scopes registrados vigentes consultados a `client-registry` | FR-042; FR-082 de `client-registry` |
| Aviso de revocación a `authorization` (salida) | `sub`, `client_id`, causa cliente revocado | FR-035 (US-006) |

## Fuera del alcance de esta historia

- Idempotencia general de avisos (FR-043) → [US-008](US-008-account-lifecycle-notices.md)
- Auditoría de revocaciones y recortes → [US-010](US-010-audit-trail-and-admin-query.md)
- Decisión y pantalla con cliente no activo → [US-001](US-001-consent-decision-for-authorization.md), [US-004](US-004-consent-screen.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende de US-006 (FR-035), listada; requiere el cambio en `client-registry` listado en el contexto.
- [x] **Negociable** — describe la regla, no la implementación.
- [x] **Valiosa** — evita accesos residuales de clientes dados de baja.
- [x] **Estimable** — reglas acotadas.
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
