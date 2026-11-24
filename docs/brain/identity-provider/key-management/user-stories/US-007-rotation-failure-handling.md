# US-007 — Manejar fallos de la rotación automática

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-011, FR-012, FR-013, FR-014, BR-007 |
| Depende de | US-006 |

## Historia

**Como** contexto `authorization`
**quiero** que, si la rotación automática falla, la clave actual siga firmando mientras se reintenta, y que deje de firmar si se superan 97 días
**para** seguir emitiendo tokens ante fallos breves sin firmar indefinidamente con una clave vencida.

## Contexto

Si generar la siguiente o activarla falla (por ejemplo, Postgres no responde), la clave actual sigue activa, se guarda un evento y se reintenta con espera exponencial de 1 minuto a 1 hora (FR-011). Al cumplir 97 días sin rotar, la clave pasa a retirada (FR-012) y la firma con ese algoritmo se rechaza (FR-013). Cuando la rotación por fin se completa, la clave nueva se activa de inmediato (FR-014).

## Criterios de aceptación

```gherkin
# language: es
Característica: Fallos de la rotación automática

	Antecedentes:
		Dado que la clave "es-1" es la activa de ES256 desde el día 0

	@FR-011 @BR-007
	Escenario: La generación falla y se reintenta
		Dado que en el día 89 la base de datos no responde
		Cuando el programador de rotación intenta generar la clave siguiente
		Entonces "es-1" sigue activa
		Y se guarda un evento de fallo de rotación para ES256
		Y el siguiente intento ocurre como pronto 1 minuto después

	@FR-011
	Escenario: Espera exponencial con máximo de 1 hora
		Dado que la rotación de ES256 ha fallado 10 veces seguidas
		Cuando se programa el siguiente intento
		Entonces la espera no supera 1 hora

	@FR-011
	Escenario: El reintento tiene éxito antes del límite
		Dado que la rotación de ES256 falló en el día 89 y la base de datos vuelve en el día 91
		Cuando se completa la rotación
		Entonces existe una clave siguiente "es-2" que se activa tras 24 horas publicada

	@FR-012 @FR-013
	Escenario: Se supera el límite de 97 días
		Dado que la rotación de ES256 falla de forma continua
		Cuando "es-1" cumple 97 días como activa
		Entonces "es-1" es una clave retirada
		Y se guarda un evento de deshabilitación por límite
		Y las solicitudes de firma con "ES256" se rechazan

	@FR-014
	Escenario: Rotación completada tras el límite
		Dado que ES256 no tiene clave activa desde el día 97
		Cuando la rotación se completa en el día 98
		Entonces la clave nueva de ES256 se activa de inmediato, sin pre-publicación
		Y las solicitudes de firma con "ES256" vuelven a funcionar
```

## Reglas de negocio aplicadas

- BR-007: reintentos con espera exponencial (1 minuto a 1 hora), límite de 97 días, activación inmediata al completarse.

## Notas de UX/UI

N/A — el contexto no tiene interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Evento de fallo de rotación | tipo, `kid`, `alg`, fecha, actor | FR-037 |
| Evento de deshabilitación por límite | tipo, `kid`, `alg`, fecha, actor | FR-037 |

## Fuera del alcance de esta historia

- Avisar o alertar a una persona → no forma parte del MVP (no se definió)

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
