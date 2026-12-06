# US-011 — Verificar y guardar contraseñas para authentication

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-036, FR-037, FR-038, FR-039, FR-096, BR-003 |
| Depende de | [US-001](US-001-self-registration.md) |

## Historia

**Como** `authentication`
**quiero** que el dueño de las cuentas verifique y guarde las contraseñas
**para** autenticar usuarios sin custodiar credenciales.

## Contexto

`authentication` nunca lee la contraseña guardada. El identificador es solo el correo, porque el teléfono es un dato de contacto. El tiempo equivalente es NFR-007, en [US-024](US-024-quality-and-non-functional.md).

## Criterios de aceptación

```gherkin
# language: es
Característica: Verificación de contraseñas

	Antecedentes:
		Dado la cuenta activa "u-42" con correo "ana@yimall.co" y contraseña "Camion#2026"

	@FR-036
	Esquema del escenario: Contraseña correcta
		Dado "u-42" está en estado "<estado>"
		Cuando "authentication" envía "Ana@Yimall.co" y "Camion#2026"
		Entonces recibe que es correcta, el "sub" y el estado "<estado>"

		Ejemplos:
			| estado      |
			| activa      |
			| desactivada |
			| en borrado  |

	@FR-036 @FR-037 @BR-003
	Esquema del escenario: La misma respuesta negativa
		Dado la cuenta pendiente "u-9" con correo "eva@yimall.co" y contraseña "Ruta#2026x"
		Cuando "authentication" envía "<correo>" y "<contraseña>"
		Entonces recibe la misma respuesta de contraseña incorrecta, sin "sub" ni estado

		Ejemplos:
			| correo          | contraseña  |
			| ana@yimall.co   | Otra#2026   |
			| nadie@yimall.co | Camion#2026 |
			| eva@yimall.co   | Ruta#2026x  |

	@FR-038
	Escenario: Buscar para la recuperación
		Cuando "authentication" busca "ana@yimall.co" para la recuperación
		Entonces recibe el "sub" y el estado de "u-42"

	@FR-038
	Escenario: Correo inexistente en la recuperación
		Cuando "authentication" busca "nadie@yimall.co" para la recuperación
		Entonces recibe que no existe

	@FR-096
	Escenario: Consultar por sub
		Cuando "authentication" consulta el "sub" de "u-42"
		Entonces recibe "ana@yimall.co" y el estado "activa"

	@FR-039
	Escenario: Guardar la contraseña recuperada
		Cuando "authentication" pide guardar "Nueva#2026x" para "u-42"
		Entonces recibe la confirmación
		Y solo "Nueva#2026x" se acepta para "u-42"
```

## Reglas de negocio aplicadas

- BR-003: sin verificar el correo no se puede iniciar sesión; las cuentas pendientes se conservan sin límite.

## Notas de UX/UI

N/A — interfaz interna sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Verificar contraseña | correo, contraseña → correcta, `sub`, estado | FR-036 |
| Guardar contraseña | `sub`, contraseña ya validada → confirmación | FR-039 |

## Fuera del alcance de esta historia

- Factores → [US-012](US-012-second-factors-and-backup-codes.md)
- Almacenamiento con Argon2id → [US-024](US-024-quality-and-non-functional.md)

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
