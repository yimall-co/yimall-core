# US-004 — Aceptar solo datos y contraseñas válidos

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-014, FR-015, FR-016, FR-029, FR-082, BR-002, BR-008, BR-009, BR-013, BR-016 |
| Depende de | ninguna |

## Historia

**Como** visitante
**quiero** saber qué dato o regla de contraseña incumplo
**para** corregirlo y tener una cuenta con datos correctos y una contraseña segura.

## Contexto

Estas validaciones se aplican en todas las altas y cambios. La política de contraseñas es la BR-010 de `authentication`: de 8 a 64 caracteres, mayúscula, minúscula, número, símbolo y no filtrada. El contenido de la lista local es la OQ-002 de `authentication`, que no afecta al comportamiento descrito aquí.

## Criterios de aceptación

```gherkin
# language: es
Característica: Validación de datos y contraseñas

	Antecedentes:
		Dado hoy es 2026-12-02
		Y la cuenta "u-7" tiene el alias "Ana.Gomez"

	@FR-014 @BR-002 @BR-016
	Esquema del escenario: Datos inválidos
		Cuando se envía "<campo>" con el valor "<valor>"
		Entonces la operación se rechaza indicando "<campo>"

		Ejemplos:
			| campo     | valor                           |
			| nombre    |                                 |
			| apellidos | (101 caracteres)                |
			| correo    | ana.yimall.co                   |
			| correo    | (255 caracteres)                |
			| teléfono  | 3001234567                      |
			| alias     | ab                              |
			| alias     | ana gomez                       |

	@FR-014 @BR-016
	Escenario: Teléfono repetido
		Dado "u-7" tiene el teléfono "+573001234567"
		Cuando otra cuenta guarda el teléfono "+573001234567"
		Entonces se acepta

	@FR-015 @BR-008
	Esquema del escenario: Edad mínima
		Cuando se envía la fecha de nacimiento "<fecha>"
		Entonces <resultado>

		Ejemplos:
			| fecha      | resultado               |
			| 2008-12-02 | se acepta               |
			| 2008-12-03 | la operación se rechaza |

	@FR-016 @BR-009
	Escenario: Alias ocupado con otras mayúsculas
		Cuando otra cuenta pide el alias "ana.gomez"
		Entonces se rechaza

	@FR-029 @BR-013
	Esquema del escenario: Contraseña que incumple la política
		Cuando se envía la contraseña "<contraseña>"
		Entonces se rechaza indicando "<regla>"

		Ejemplos:
			| contraseña  | regla                |
			| Ab#1        | longitud             |
			| camion#2026 | falta una mayúscula  |
			| Camion2026  | falta un símbolo     |

	@FR-029 @BR-013
	Escenario: Contraseña filtrada
		Dado "Camion#2026" aparece en la API de contraseñas filtradas
		Cuando se envía "Camion#2026"
		Entonces se rechaza indicando que es una contraseña filtrada

	@FR-082
	Escenario: La API de contraseñas filtradas no responde
		Dado la API no responde en 2 segundos
		Y la contraseña enviada está en la lista local
		Cuando se comprueba la contraseña
		Entonces se rechaza por la lista local
```

## Reglas de negocio aplicadas

- BR-002: correo, nombre, apellidos y fecha de nacimiento son obligatorios en una cuenta activa; el correo es único.
- BR-008: el titular debe tener 18 años cumplidos.
- BR-009: alias único sin distinguir mayúsculas, de 3 a 30 letras, números, puntos o guiones bajos.
- BR-013: toda contraseña cumple la BR-010 de `authentication`; cambiarla cierra todas las sesiones.
- BR-016: el teléfono es solo contacto en E.164: sin verificar, repetible, sin uso para iniciar sesión y sin entrega a clientes.

## Notas de UX/UI

Los errores se muestran junto a cada campo, con texto y no solo con color (WCAG 2.2 AA).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Nombre, apellidos | 1 a 100 caracteres Unicode | Obligatorios |
| Correo | hasta 254 caracteres | Único sin distinguir mayúsculas |
| Teléfono | E.164 | Opcional |
| Alias | 3 a 30; letras, números, punto y guion bajo | Opcional |
| API de contraseñas filtradas | k-anonymity; 2 segundos | Sección 15 del SPEC |

## Fuera del alcance de esta historia

- Foto → [US-005](US-005-profile-picture.md)
- Verificar el teléfono → [PROP-005](../proposals/PROP-005-phone-verification.md)
- Verificar la identidad con documento → [PROP-006](../proposals/PROP-006-document-identity-verification.md)

## Preguntas abiertas

- ninguna. La OQ-002 de `authentication` (contenido, origen y actualización de la lista local) no bloquea FR-082 ni esta historia: el comportamiento se prueba con cualquier lista local inyectada (decisión del usuario, 2026-12-06).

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
