# US-009 — Limitar los registros por dirección IP

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-053, FR-054, BR-005 |
| Depende de | US-001; US-008 para los escenarios de FR-054 |

## Historia

**Como** integrador
**quiero** que el registro limite cuántos clientes puede registrar cada dirección IP por hora, sumando los registros abiertos y los con token, y me indique cuándo reintentar
**para** que el registro siga disponible para mí aunque otros intenten saturarlo con altas masivas.

## Contexto

Una dirección IP puede completar como máximo 5 registros por hora, sumando los abiertos y los con initial access token (BR-005). Si una IP intenta un registro después de haber completado 5 en la última hora, el registro responde 429 con la cabecera `Retry-After` y no crea el cliente (FR-053). Los registros con token completados cuentan para ese límite igual que los abiertos (FR-054). El límite cuenta registros **completados**, en la última hora desde el momento del intento.

El valor exacto de la cabecera `Retry-After` es la pregunta OQ-024; no bloquea esta historia, así que los escenarios solo exigen que la cabecera esté presente.

## Criterios de aceptación

```gherkin
# language: es
Característica: Límite de registros por dirección IP

	Antecedentes:
		Dado un integrador con metadatos válidos

	@FR-053 @BR-005
	Escenario: El sexto registro de una IP en una hora se rechaza con 429
		Dado que la IP "203.0.113.10" completó 5 registros abiertos entre las 10:00 y las 10:40 UTC
		Cuando la IP "203.0.113.10" intenta un registro abierto a las 10:45 UTC
		Entonces el registro responde con código 429
		Y la respuesta incluye la cabecera "Retry-After"
		Y no se crea ningún cliente

	@FR-053 @BR-005
	Escenario: El quinto registro de una IP en una hora se acepta
		Dado que la IP "203.0.113.10" completó 4 registros abiertos en la última hora
		Cuando la IP "203.0.113.10" intenta un registro abierto
		Entonces el registro responde con código 201

	@FR-054 @FR-053 @BR-005
	Escenario: Los registros con token completados cuentan para el límite
		Dado que la IP "203.0.113.10" completó 3 registros abiertos y 2 registros con token entre las 10:00 y las 10:40 UTC
		Cuando la IP "203.0.113.10" intenta un registro abierto a las 10:45 UTC
		Entonces el registro responde con código 429
		Y la respuesta incluye la cabecera "Retry-After"
		Y no se crea ningún cliente

	@FR-053 @FR-054 @BR-005
	Escenario: Un registro con token también se rechaza cuando la IP alcanzó el límite
		Dado que la IP "203.0.113.10" completó 5 registros abiertos entre las 10:00 y las 10:40 UTC
		Y un initial access token válido, vigente y sin usar
		Cuando la IP "203.0.113.10" intenta a las 10:45 UTC un registro con ese token y metadatos válidos de un cliente máquina a máquina
		Entonces el registro responde con código 429
		Y la respuesta incluye la cabecera "Retry-After"
		Y no se crea ningún cliente

	@FR-053 @BR-005
	Escenario: Los registros con más de una hora de antigüedad dejan de contar
		Dado que la IP "203.0.113.10" completó registros abiertos a las 10:00, 10:10, 10:20, 10:30 y 10:40 UTC
		Cuando la IP "203.0.113.10" intenta un registro abierto a las 11:05 UTC
		Entonces el registro responde con código 201

	@FR-053 @BR-005
	Escenario: El límite de una IP no afecta a otra IP
		Dado que la IP "203.0.113.10" completó 5 registros en la última hora
		Cuando la IP "198.51.100.7" intenta un registro abierto
		Entonces el registro responde con código 201

	@FR-053 @BR-005
	Escenario: Los intentos rechazados no cuentan como registros completados
		Dado que la IP "203.0.113.10" completó 4 registros abiertos en la última hora
		Y que en esa misma hora recibió 3 respuestas 400 "invalid_redirect_uri"
		Cuando la IP "203.0.113.10" intenta un registro abierto con metadatos válidos
		Entonces el registro responde con código 201
```

> **Nota (OQ-024):** el valor que lleva la cabecera `Retry-After` es la pregunta OQ-024. No bloquea la historia: los escenarios exigen la presencia de la cabecera, no su valor.

## Reglas de negocio aplicadas

- BR-005: una dirección IP puede completar como máximo 5 registros por hora, sumando los abiertos y los con token.

## Notas de UX/UI

N/A — API sin interfaz gráfica.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Respuesta de límite | Código 429 con cabecera `Retry-After` | FR-053; el valor de la cabecera es la pregunta OQ-024 |
| Ventana | Última hora desde el intento | Cuenta registros completados, abiertos y con token (FR-054) |

## Fuera del alcance de esta historia

- Validación del initial access token y del registro con token → [US-008](US-008-token-registration.md)
- Límites de tamaño del cuerpo, de longitud de campos y de número de redirect URIs (OQ-011, sin requisito en el MVP).

## Preguntas abiertas

- ninguna (OQ-024, sobre el valor de `Retry-After`, no bloquea esta historia)

## Verificación INVEST

- [x] **Independiente** — FR-053 solo necesita US-001; los escenarios de FR-054 necesitan además el registro con token de US-008.
- [x] **Negociable** — describe el límite, no su implementación.
- [x] **Valiosa** — protege la disponibilidad del registro.
- [x] **Estimable** — el límite está cuantificado.
- [x] **Pequeña** — una regla acotada.
- [x] **Comprobable** — cada criterio de aceptación es verificable.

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
