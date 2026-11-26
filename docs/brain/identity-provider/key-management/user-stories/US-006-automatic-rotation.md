# US-006 — Rotación automática de claves cada 90 días

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-11-24; OQ-001 respondida el 2026-11-24) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-006, FR-007, FR-008, FR-009, FR-010, BR-005, BR-006, BR-013, NFR-006, NFR-007, NFR-008 |
| Depende de | US-001, US-002 |

## Historia

**Como** verificador (el `resource-server` o un cliente)
**quiero** que las claves del Identity Provider roten solas cada 90 días, con la clave nueva publicada 24 horas antes y la anterior publicada hasta que expiren sus tokens
**para** que la rotación nunca invalide un token válido mientras limita el tiempo de uso de cada clave.

## Contexto

Rotación normal (BR-005): faltando 24 horas para que la clave activa cumpla 90 días, se genera y publica la siguiente (FR-006); a los 90 días la siguiente pasa a activa y la anterior a retirada (FR-007). La retirada sigue publicada sin firmar (FR-008) y, si es de cifrado, sigue descifrando (FR-010), durante la vida máxima de token + 24 horas; luego expira (FR-009, FR-010). La vida máxima de token es 15 minutos (BR-008 de `authorization`; respuesta a OQ-001), así que una clave retirada expira 24 horas y 15 minutos después de retirarse.

## Criterios de aceptación

```gherkin
# language: es
Característica: Rotación automática

	Antecedentes:
		Dado que la clave "rs-1" es la activa de RS256 desde el día 0

	@FR-006 @BR-005
	Escenario: Pre-publicación 24 horas antes
		Cuando llega el día 89 (faltan 24 horas para 90 días como activa)
		Entonces existe una clave siguiente "rs-2" de RS256 publicada en el JWKS
		Y "rs-1" sigue siendo la activa

	@FR-007
	Escenario: Activación a los 90 días
		Dado que "rs-2" está publicada como siguiente desde el día 89
		Cuando llega el día 90
		Entonces "rs-2" es la activa de RS256
		Y "rs-1" es una clave retirada

	@FR-008
	Escenario: La clave retirada sigue publicada pero no firma
		Dado que "rs-1" está retirada
		Cuando un verificador pide el JWKS
		Entonces incluye "rs-1"
		Y ninguna firma nueva de RS256 lleva "kid" igual a "rs-1"

	@FR-009 @BR-006
	Escenario: La clave retirada expira
		Dado que "rs-1" se retiró en el día 90
		Cuando pasan 24 horas y 15 minutos (vida máxima de token de 15 minutos más 24 horas) desde su retirada
		Entonces "rs-1" está expirada, no aparece en el JWKS y su material privado no existe

	@FR-010 @BR-013
	Escenario: Una clave de cifrado retirada sigue descifrando
		Dado que "enc-1" de RSA-OAEP está retirada y aún no cumple la vida máxima de token más 24 horas
		Cuando "authorization" pide descifrar un request object con "kid" igual a "enc-1"
		Entonces el gestor lo descifra

	@NFR-006
	Escenario: Un verificador con caché de 1 hora no falla tras la rotación
		Dado un verificador que refrescó el JWKS por última vez en el día 89 + 23 horas
		Cuando recibe un token firmado con "rs-2" justo después de la activación del día 90
		Entonces lo verifica con su JWKS en caché

	@NFR-007
	Escenario: Dos instancias rotan a la vez
		Dado dos instancias del Identity Provider en el día 89
		Cuando ambas ejecutan la rotación automática
		Entonces hay exactamente una clave siguiente y una activa de RS256
```

## Reglas de negocio aplicadas

- BR-005: rotación cada 90 días con pre-publicación de 24 horas.
- BR-006: retirada durante la vida máxima de token (15 minutos) + 24 horas.
- BR-013: las claves de cifrado tienen el mismo ciclo de vida.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Estados de la clave | siguiente → activa → retirada → expirada | Diagrama en la sección 11 del SPEC |

## Fuera del alcance de esta historia

- Fallos de la rotación → [US-007](US-007-rotation-failure-handling.md)
- Rotación manual → [US-008](US-008-admin-manual-rotation.md)

## Preguntas abiertas

- Ninguna. OQ-001 se respondió el 2026-11-24: la vida máxima de token es 15 minutos.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta valor por sí sola al actor.
- [x] **Estimable** — la vida máxima de token es conocida (15 minutos).
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — la expiración (FR-009, FR-010) se verifica a las 24 horas y 15 minutos de la retirada.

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
