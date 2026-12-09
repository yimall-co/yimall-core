# US-019 — Entrega push de SETs

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-058, FR-059, FR-060, BR-017 |
| Depende de | US-014 |

## Historia

**Como** cliente receptor con entrega push
**quiero** recibir cada SET en mi endpoint con reintentos si estoy caído
**para** no perder señales por una caída breve de mi servicio.

## Contexto

Con entrega push, cada SET se envía al endpoint configurado según la RFC 8935 y se da por entregado con una respuesta 202 (FR-058). Sin confirmación se reintenta desde 1 segundo duplicando hasta 5 minutos durante 24 horas desde la generación (FR-059); pasado ese plazo se descarta y se audita (FR-060).

## Criterios de aceptación

```gherkin
# language: es
Característica: Entrega push

	Antecedentes:
		Dado que "app-fletes" tiene un stream push en estado "enabled" con endpoint "https://fletes.co/ssf"

	@FR-058 @BR-017
	Escenario: Entrega confirmada
		Cuando se genera un SET para "app-fletes"
		Entonces se envía a "https://fletes.co/ssf" según la RFC 8935
		Y si el receptor responde 202 el SET queda entregado

	@FR-059 @BR-017
	Escenario: Reintentos con intervalo creciente
		Dado que "https://fletes.co/ssf" no responde
		Cuando se genera un SET para "app-fletes"
		Entonces los intervalos entre intentos son 1 s, 2 s, 4 s y siguen duplicándose hasta 5 minutos
		Y se sigue intentando cada 5 minutos

	@FR-059
	Escenario: Entrega tras una caída breve
		Dado que "https://fletes.co/ssf" no respondió durante 2 horas
		Cuando vuelve a responder 202
		Entonces el SET queda entregado en el siguiente intento

	@FR-060 @BR-017
	Escenario: Descarte a las 24 horas
		Dado que un SET para "app-fletes" lleva 24 horas sin confirmarse
		Cuando se cumple el plazo
		Entonces el SET se descarta y no se vuelve a intentar
		Y se guarda un evento de auditoría de SET descartado
```

## Reglas de negocio aplicadas

- BR-017: reintentos durante 24 horas; descarte auditado.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Envío push | SET al endpoint configurado; éxito = 202 | FR-058; RFC 8935, sección 2 |

## Fuera del alcance de esta historia

- Entrega poll → [US-020](US-020-poll-delivery.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — necesita SETs generados (US-014).
- [x] **Negociable** — sigue la RFC 8935.
- [x] **Valiosa** — señales fiables pese a caídas breves.
- [x] **Estimable** — plazos definidos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba automatizable.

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
