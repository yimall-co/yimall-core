# US-005 — Poner, cambiar y quitar mi foto

| Campo | Valor |
|---|---|
| Estado | `draft` (aprobada el 2026-12-06; bloqueada por OQ-017) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-017, FR-018, FR-019, BR-010 |
| Depende de | [US-006](US-006-view-and-edit-profile.md) |

## Historia

**Como** usuario final
**quiero** tener una foto en mi perfil
**para** que las aplicaciones de Yimall me muestren como quiero.

## Contexto

La URL de la foto se entrega a los clientes como claim `picture`. Es pública, pero no adivinable.

## Criterios de aceptación

```gherkin
# language: es
Característica: Foto de perfil

	@FR-017 @BR-010
	Esquema del escenario: Foto admitida
		Cuando el usuario envía una imagen <formato> de <tamaño>
		Entonces se guarda y se sirve en una URL pública no adivinable

		Ejemplos:
			| formato | tamaño                            |
			| JPEG    | 2.097.152 bytes (2 MiB exactos)   |
			| PNG     | 307.200 bytes                     |
			| WebP    | 307.200 bytes                     |

	@FR-018 @BR-010
	Esquema del escenario: Foto rechazada
		Dado el usuario ya tiene una foto
		Cuando envía <archivo>
		Entonces se rechaza
		Y conserva la foto actual

		Ejemplos:
			| archivo                                      |
			| un JPEG de 2.097.153 bytes                   |
			| un GIF                                       |
			| un PDF con el nombre "foto.png"              |

	@FR-019 @BR-010
	Esquema del escenario: La foto anterior deja de servirse
		Dado el usuario tiene una foto en la URL "P"
		Cuando <acción> la foto
		Entonces la URL "P" ya no devuelve la imagen

		Ejemplos:
			| acción    |
			| reemplaza |
			| quita     |
```

## Reglas de negocio aplicadas

- BR-010: foto JPEG, PNG o WebP de hasta 2 MiB (2.097.152 bytes), en una URL pública no adivinable.

## Notas de UX/UI

Pantalla «Mi cuenta», opción de cambiar o quitar la foto.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Foto | JPEG, PNG o WebP; ≤ 2.097.152 bytes (2 MiB) | Se comprueba el contenido, no la extensión |
| `picture` | URL | Claim |

## Fuera del alcance de esta historia

- Entrega de claims → [US-013](US-013-account-data-for-authorization.md)

## Preguntas abiertas

- OQ-017: qué almacenamiento de objetos guarda las fotos y cómo se garantiza su eliminación. Bloquea FR-017 a FR-019.

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — aporta el beneficio descrito al actor.
- [ ] **Estimable** — falta el almacenamiento (OQ-017).
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio se verifica con pruebas, inspección, análisis o demostración.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [ ] Ninguna pregunta abierta bloquea esta historia (OQ-017).
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (2026-12-06).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
