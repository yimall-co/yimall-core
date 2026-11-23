# US-011 — Leer el propio registro (RFC 7592)

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-055, FR-056, FR-067, FR-068, FR-069, BR-011 |
| Depende de | US-001 |

## Historia

**Como** cliente registrado
**quiero** leer mi registro en mi endpoint de configuración del cliente con mi registration access token
**para** comprobar en cualquier momento con qué metadatos estoy registrado, sin depender del administrador.

## Contexto

Cada cliente tiene su propio **endpoint de configuración del cliente** (`registration_client_uri`), que recibe al registrarse junto con su registration access token (RFC 7592). Un cliente activo lee su registro con ese token y recibe todos sus metadatos registrados, nunca el `client_secret`, porque solo se guarda su hash (NFR-002).

Las reglas de acceso al endpoint de configuración (FR-067 a FR-069) se aplican igual a la lectura, la actualización y la eliminación: sin token válido o con token de otro cliente, 401 `invalid_token`; cliente revocado, 401 `invalid_token`; cliente suspendido, 403 (BR-011). Esta historia las verifica para las tres operaciones.

## Criterios de aceptación

```gherkin
# language: es
Característica: Lectura del propio registro

	Antecedentes:
		Dado un cliente con "client_id" "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d", método "client_secret_basic", client_name "Panel de flota" y redirect URI "https://panel.ejemplo.co/callback"
		Y su registration access token vigente "rat-a1"
		Y otro cliente con "client_id" "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1" y registration access token vigente "rat-b1"

	@FR-055
	Escenario: Un cliente activo lee todos sus metadatos registrados
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está activo
		Cuando el cliente lee su endpoint de configuración con "rat-a1"
		Entonces el registro responde con código 200
		Y el cuerpo incluye todos sus metadatos registrados, entre ellos client_name "Panel de flota" y redirect URI "https://panel.ejemplo.co/callback"

	@FR-056
	Escenario: La lectura nunca incluye el client_secret
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está activo
		Cuando el cliente lee su endpoint de configuración con "rat-a1"
		Entonces la respuesta no incluye "client_secret"

	@FR-067
	Esquema del escenario: Sin un registration access token válido del propio cliente se responde 401
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está activo
		Cuando se pide <operación> en el endpoint de configuración del cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" <token>
		Entonces el registro responde con código 401 y el error "invalid_token"

		Ejemplos:
			| operación  | token                                                          |
			| leer       | sin registration access token                                  |
			| leer       | con el token "rat-zzz", que no existe                          |
			| leer       | con "rat-b1", del cliente "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1" |
			| actualizar | con "rat-b1", del cliente "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1" |
			| eliminar   | con "rat-b1", del cliente "d93b07e2a8c4f1b6d0e9a3c7f5b2d8e4a1" |

	@FR-068
	Esquema del escenario: Un cliente revocado recibe 401 en su endpoint de configuración
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está revocado
		Cuando se pide <operación> en su endpoint de configuración con "rat-a1"
		Entonces el registro responde con código 401 y el error "invalid_token"

		Ejemplos:
			| operación  |
			| leer       |
			| actualizar |
			| eliminar   |

	@FR-069 @BR-011
	Esquema del escenario: Un cliente suspendido recibe 403 en su endpoint de configuración
		Dado que el cliente "c8f1a2b7d4e9f03a6c5b1d8e2f7a9c4b0d" está suspendido
		Cuando el cliente pide <operación> en su endpoint de configuración con "rat-a1"
		Entonces el registro responde con código 403

		Ejemplos:
			| operación  |
			| leer       |
			| actualizar |
			| eliminar   |
```

## Reglas de negocio aplicadas

- BR-011: un cliente suspendido no puede leer, actualizar ni eliminar su registro por la RFC 7592.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Endpoint de configuración del cliente | `registration_client_uri` del cliente, lectura según RFC 7592, sección 2.1 | Solo sobre TLS (NFR-004) |
| Cabecera `Authorization` | `Bearer <registration access token>` (RFC 6750) | FR-067 |
| Respuesta de lectura | 200 con todos los metadatos registrados, sin `client_secret` | FR-055, FR-056 |
| Errores | 401 `invalid_token` (sin token, inválido, de otro cliente o cliente revocado); 403 (cliente suspendido) | FR-067 a FR-069 |

## Fuera del alcance de esta historia

- Actualizar el registro → [US-012](US-012-update-client-registration.md)
- Eliminar el registro → [US-014](US-014-delete-client-registration.md)
- Suspender, reactivar y revocar → [US-017](US-017-admin-client-status.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — solo necesita un cliente creado por US-001; los estados suspendido y revocado se pueden preparar como datos de prueba.
- [x] **Negociable** — describe la necesidad, no una implementación.
- [x] **Valiosa** — el cliente consulta su registro por sí solo.
- [x] **Estimable** — RFC 7592 y SPEC lo definen.
- [x] **Pequeña** — una operación y sus reglas de acceso.
- [x] **Comprobable** — códigos y errores concretos.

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
