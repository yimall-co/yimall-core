# US-018 — Señal `credential-compromise`

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-057, FR-079, BR-008, BR-016, BR-022 |
| Depende de | US-004, US-014 |

## Historia

**Como** cliente receptor
**quiero** saber que la credencial de un usuario relacionado conmigo está bajo ataque desde muchas IP
**para** pedirle una verificación adicional o vigilar su actividad.

## Contexto

Solo la detección «muchas IP, una cuenta» (US-004) dispara `credential-compromise` (BR-008, BR-016). Destinatarios: los `client_id` que devuelve la consulta de pertenencia en ese momento para el `sub` sujeto de la alerta (FR-057). El SET lleva `credential_type` `password` (FR-079; BR-022, responde OQ-007).

## Criterios de aceptación

```gherkin
# language: es
Característica: credential-compromise

	Antecedentes:
		Dado que "app-fletes" tiene un stream en estado "enabled" que pide "credential-compromise"
		Y "7f3c…" tiene tokens activos en "app-fletes"

	@FR-057 @FR-079 @BR-008 @BR-016 @BR-022
	Escenario: La alerta de muchas IP genera la señal
		Cuando se crea una alerta "muchas IP, una cuenta" con sujeto "7f3c…"
		Entonces se genera un SET "credential-compromise" para "app-fletes" con sujeto "7f3c…"
		Y el SET tiene "credential_type" "password"

	@FR-057 @BR-016
	Escenario: Otras alertas no generan la señal
		Cuando se crea una alerta "una IP, muchas cuentas" que incluye fallos contra "7f3c…"
		Entonces no se genera ningún SET "credential-compromise"
```

## Reglas de negocio aplicadas

- BR-008: la señal a clientes es una de las dos acciones automáticas.
- BR-016: `credential-compromise` solo por «muchas IP, una cuenta».
- BR-022: `credential-compromise` lleva `credential_type` `password`.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| SET `credential-compromise` | `credential_type` `password` | FR-079 |

## Fuera del alcance de esta historia

- Revocación automática de sesiones → [PROP-005](../proposals/PROP-005-automatic-session-revocation-on-detection.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — usa la alerta de US-004 y el formato de US-014.
- [x] **Negociable** — sigue RISC 1.0.
- [x] **Valiosa** — los clientes reaccionan a un ataque en curso.
- [x] **Estimable** — OQ-007 respondida (BR-022).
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
