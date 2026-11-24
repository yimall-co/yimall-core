# US-012 — Custodia cifrada del material privado

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-031, FR-032, FR-033, BR-009, NFR-001, NFR-002 |
| Depende de | ninguna |

## Historia

**Como** administrador
**quiero** que el material privado se guarde cifrado con la clave maestra y que ninguna interfaz lo exponga
**para** que una copia de la base de datos o un registro (log) no revele las claves privadas del Identity Provider.

## Contexto

El material privado se guarda en Postgres cifrado con una clave maestra fija que llega con la configuración del despliegue (BR-009, FR-031). Ninguna interfaz lo devuelve (FR-032) y nunca aparece en claro en el almacenamiento, los registros ni las respuestas (NFR-001). Si al arrancar falta la clave maestra o no descifra el material guardado, el Identity Provider arranca sin firmar: publica el JWKS y el descubrimiento, rechaza firmas y descifrados y no genera ni rota claves (FR-033). Las interfaces públicas y de administración solo se sirven por TLS (NFR-002). La custodia en KMS/HSM es la PROP-001 y la rotación de la clave maestra, la PROP-002.

## Criterios de aceptación

```gherkin
# language: es
Característica: Custodia del material privado

	@FR-031 @NFR-001
	Escenario: El material se guarda cifrado
		Dado que se genera la clave "ed-1"
		Cuando se inspecciona la fila de "ed-1" en Postgres
		Entonces el material privado no aparece en claro
		Y solo se puede descifrar con la clave maestra configurada

	@FR-032 @NFR-001
	Esquema del escenario: Ninguna interfaz expone material privado
		Cuando se consulta "<interfaz>"
		Entonces la respuesta no contiene los parámetros "d", "p", "q", "dp", "dq" ni "qi"

		Ejemplos:
			| interfaz                         |
			| el JWKS                          |
			| el documento de descubrimiento   |
			| la consulta de claves del administrador |

	@NFR-001
	Escenario: Los registros no contienen material privado
		Dado que se generan, rotan y revocan claves
		Cuando se inspeccionan los registros (logs) del Identity Provider
		Entonces no contienen material privado en claro

	@FR-033
	Esquema del escenario: Arranque sin clave maestra válida
		Dado que hay claves guardadas y <situación>
		Cuando el Identity Provider arranca
		Entonces el JWKS y el documento de descubrimiento responden con las claves públicas guardadas
		Y las solicitudes de firma y de descifrado se rechazan
		Y no se genera, activa ni rota ninguna clave

		Ejemplos:
			| situación                                   |
			| falta la clave maestra en la configuración   |
			| la clave maestra no descifra el material     |

	@NFR-002
	Escenario: Solo TLS
		Cuando un verificador pide el JWKS por una conexión sin TLS
		Entonces no recibe el JWKS
```

## Reglas de negocio aplicadas

- BR-009: custodia en Postgres cifrado con clave maestra fija.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Clave maestra | secreto de la configuración del despliegue | Fija en el MVP |
| Material privado | bytes cifrados | Destruido según BR-010 |

## Fuera del alcance de esta historia

- KMS/HSM externo → [PROP-001](../proposals/PROP-001-external-kms-hsm-custody.md)
- Rotación de la clave maestra → [PROP-002](../proposals/PROP-002-master-key-rotation.md)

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
- [x] Aprobada por el usuario o responsable de producto (2026-11-24).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
