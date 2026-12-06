# US-022 — Registrar y consultar la auditoría

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-073, FR-074, FR-080, FR-105, BR-025, BR-031 |
| Depende de | [US-017](US-017-administrator-check.md) |

## Historia

**Como** administrador
**quiero** consultar qué pasó con una cuenta y quién lo hizo
**para** investigar un incidente aunque la cuenta ya esté borrada.

## Contexto

La auditoría no guarda datos del perfil. Por eso se puede conservar al eliminar los datos personales. Si el evento no lo inicia una persona, quien actúa es `sistema` (proceso programado) o el nombre del contexto que llama, y la IP y el navegador quedan vacíos y marcados como ausentes (FR-105).

## Criterios de aceptación

```gherkin
# language: es
Característica: Auditoría de cuentas

	@FR-073 @BR-025
	Esquema del escenario: Hechos registrados
		Cuando ocurre <hecho>
		Entonces existe un evento de auditoría de ese hecho

		Ejemplos:
			| hecho                                      |
			| un alta                                    |
			| una verificación del correo                |
			| un cambio de datos                         |
			| un cambio de correo                        |
			| un cambio de contraseña                    |
			| un cambio de factor                        |
			| un cambio de estado                        |
			| un cambio de rol                           |
			| una aceptación de términos                 |
			| un rechazo de términos                     |
			| una consulta de cuentas del administrador  |
			| un fallo de correo                         |

	@FR-074 @BR-025
	Escenario: Contenido del evento
		Cuando el administrador "a-1" desactiva "u-42"
		Entonces el evento contiene tipo, el "sub" de "u-42", el "sub" de "a-1", IP, navegador e instante
		Y no contiene correo, nombre, teléfono, contraseñas, códigos ni secretos

	@FR-105 @BR-025
	Esquema del escenario: Eventos que no inicia una persona
		Cuando <origen>
		Entonces el evento registra como quien actúa "<actor>"
		Y su IP y su navegador están vacíos y marcados como ausentes

		Ejemplos:
			| origen                                                              | actor          |
			| el proceso programado elimina los datos de "u-42" al terminar la gracia | sistema        |
			| "authentication" pide guardar un factor TOTP de "u-42"              | authentication |

	@FR-080 @BR-031
	Escenario: Consulta filtrada
		Dado 120 eventos de "u-42" en noviembre de 2026
		Cuando el administrador los consulta por "sub" y rango de fechas
		Entonces recibe 100 en la primera página, del más reciente al más antiguo

	@FR-080 @BR-031
	Escenario: Filtro por tipo
		Dado "u-42" tiene 3 eventos de tipo «cambio de estado» y 2 de tipo «cambio de correo»
		Cuando el administrador consulta la auditoría por "sub" de "u-42" y tipo «cambio de estado»
		Entonces recibe solo los 3 eventos de tipo «cambio de estado»

	@FR-080 @BR-025
	Escenario: Cuenta borrada
		Dado los datos de "u-42" se eliminaron
		Cuando el administrador consulta la auditoría por su "sub"
		Entonces recibe sus eventos
```

## Reglas de negocio aplicadas

- BR-025: auditoría indefinida con `sub`, IP y navegador, sin datos del perfil; sin persona, quien actúa es `sistema` o el contexto que llama, sin IP ni navegador.
- BR-031: filtros por valor exacto y páginas de 100; auditoría por instante descendente.

## Notas de UX/UI

N/A — API sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Filtros | `sub`, tipo, rango de fechas | Páginas de 100 |

## Fuera del alcance de esta historia

- Inmutabilidad → [US-024](US-024-quality-and-non-functional.md)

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
