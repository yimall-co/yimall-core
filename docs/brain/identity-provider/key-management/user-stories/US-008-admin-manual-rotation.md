# US-008 — Rotación manual por el administrador

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-015, FR-016, FR-020, BR-005, BR-014, NFR-006, FR-039 |
| Depende de | US-006, US-010 (autenticación de la API de administración) |

## Historia

**Como** administrador
**quiero** forzar la rotación normal de un algoritmo
**para** renovar una clave antes de tiempo (por ejemplo, por una política interna) sin invalidar tokens válidos.

## Contexto

La rotación manual es una rotación normal (BR-005): genera y publica la siguiente y, 24 horas después, la activa y retira la anterior (FR-015). Si ya hay una rotación en curso, se rechaza con 409 (FR-016). Un algoritmo no admitido se rechaza con 400 (FR-020). Errores: `rotation_in_progress` y `unsupported_algorithm` (BR-014).

## Criterios de aceptación

```gherkin
# language: es
Característica: Rotación manual

	Antecedentes:
		Dado un administrador autenticado
		Y que la clave "ed-1" es la activa de EdDSA desde el día 10

	@FR-015
	Escenario: Rotación manual de un algoritmo
		Cuando el administrador pide rotar "EdDSA" en el día 20
		Entonces existe una clave siguiente "ed-2" publicada en el JWKS
		Y 24 horas después "ed-2" es la activa y "ed-1" está retirada

	@FR-016 @BR-014
	Escenario: Rotación con otra en curso se rechaza
		Dado que ya existe una clave siguiente de EdDSA
		Cuando el administrador pide rotar "EdDSA"
		Entonces la respuesta tiene código 409 y el error "rotation_in_progress"
		Y no cambia ninguna clave

	@FR-020 @BR-014
	Escenario: Algoritmo no admitido
		Cuando el administrador pide rotar "PS256"
		Entonces la respuesta tiene código 400 y el error "unsupported_algorithm"
		Y no cambia ninguna clave

	@NFR-006
	Escenario: La rotación manual no invalida tokens
		Dado un token firmado con "ed-1" antes de la activación de "ed-2"
		Cuando un verificador con caché de 1 hora lo verifica después de la activación
		Entonces la verificación tiene éxito

	@FR-039 @BR-014
	Escenario: Administrador autenticado sin mfa
		Dado un access token válido con "acr=pwd" de una cuenta administradora activa
		Cuando pide rotar EdDSA
		Entonces se responde 401 con el error "insufficient_user_authentication"
		Y la cabecera "WWW-Authenticate" contiene "insufficient_user_authentication" y 'acr_values="mfa"'
		Y ninguna clave cambia
```

## Reglas de negocio aplicadas

- BR-005: rotación normal con pre-publicación de 24 horas.
- BR-014: códigos de rechazo de la API de administración.
- BR-014 y FR-039: un administrador autenticado sin `mfa` recibe 401 `insufficient_user_authentication` (RFC 9470).

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Rotar un algoritmo (API de administración) | `alg` de BR-001 o BR-002 | Respuestas de error: JSON `error` / `error_description` |

## Fuera del alcance de esta historia

- Revocación por compromiso → [US-009](US-009-admin-compromise-revocation.md)

## Preguntas abiertas

- Ninguna.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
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
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
