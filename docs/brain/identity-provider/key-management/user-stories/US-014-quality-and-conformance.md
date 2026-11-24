# US-014 — Calidad y conformidad del gestor de claves

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-002, NFR-003, NFR-004, NFR-005 |
| Depende de | US-002, US-003, US-004 |

## Historia

**Como** verificador (un cliente o una biblioteca de OpenID Connect)
**quiero** que el JWKS, el descubrimiento y la firma respondan rápido, estén disponibles y cumplan las pruebas de conformidad de OpenID
**para** integrarme con cualquier biblioteca estándar y confiar en que el Identity Provider responde.

## Contexto

Firma y JWKS con p95 ≤ 50 ms a 100 solicitudes por segundo (NFR-003); JWKS y descubrimiento con disponibilidad mensual ≥ 99,9 % (NFR-004); 100 % de las pruebas de los planes «Basic OP» y «Config OP» de la suite de conformidad de la OpenID Foundation (NFR-005); solo TLS (NFR-002). Los planes de conformidad necesitan también los contextos `authorization` e `identity-and-accounts`, por eso NFR-005 solo se puede verificar con ellos.

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad y conformidad

	@NFR-003
	Esquema del escenario: Latencia
		Dado una carga sostenida de 100 solicitudes por segundo a "<operación>"
		Cuando se mide la latencia durante 10 minutos
		Entonces el p95 es ≤ 50 ms

		Ejemplos:
			| operación |
			| firma     |
			| JWKS      |

	@NFR-004
	Escenario: Disponibilidad
		Cuando se mide la disponibilidad del JWKS y del documento de descubrimiento durante un mes
		Entonces es ≥ 99,9 %

	@NFR-005
	Escenario: Conformidad
		Cuando se ejecutan los planes «Basic OP» y «Config OP» de la suite de conformidad de la OpenID Foundation
		Entonces el 100 % de las pruebas pasa

	@NFR-002
	Escenario: TLS obligatorio
		Cuando se piden el JWKS, el documento de descubrimiento o la API de administración sin TLS
		Entonces no se sirve ninguna respuesta
```

## Reglas de negocio aplicadas

- Ninguna regla de negocio propia.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Suite de conformidad | OpenID Foundation, planes «Basic OP» y «Config OP» | https://openid.net/certification/ |

## Fuera del alcance de esta historia

- Conformidad de `client-registry` → su US-022

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [ ] **Independiente** — NFR-005 requiere `authorization` e `identity-and-accounts` para ejecutar los planes completos.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta valor por sí sola al actor.
- [x] **Estimable** — las reglas y los valores están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio tiene valores concretos.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
