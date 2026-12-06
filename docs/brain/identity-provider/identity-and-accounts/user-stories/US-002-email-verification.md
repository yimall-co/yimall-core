# US-002 — Verificar mi correo para activar la cuenta

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2026-12-06) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-004, FR-005, FR-006, FR-007, FR-008, FR-084, FR-085, BR-003, BR-004, BR-005, BR-027 |
| Depende de | [US-001](US-001-self-registration.md) |

## Historia

**Como** visitante
**quiero** confirmar con un código que controlo mi correo
**para** activar mi cuenta y que nadie pueda activar una con mi correo.

## Contexto

El código solo vale en el navegador que hizo el alta: así, quien registró un correo ajeno no puede aprovechar el código del dueño, ni al revés (pre-hijacking). El alta no crea una sesión (BR-027).

## Criterios de aceptación

```gherkin
# language: es
Característica: Verificación del correo en el autorregistro

	Antecedentes:
		Dado la cuenta pendiente "u-42" con correo "ana@yimall.co" creada en el navegador A
		Y el código "493027" enviado a las 10:00 UTC

	@FR-004 @BR-003
	Escenario: Código válido
		Cuando el visitante envía "493027" desde el navegador A a las 10:05 UTC
		Entonces "u-42" queda "activa" con "email_verified" verdadero

	@FR-084 @BR-027
	Escenario: Volver al inicio de sesión
		Dado la solicitud pendiente "req-1" sigue vigente
		Cuando "u-42" se verifica
		Entonces el navegador se redirige a "authentication" con "req-1"
		Y no se ha creado ninguna sesión

	@FR-085 @BR-027
	Escenario: Sin solicitud pendiente vigente
		Dado la solicitud pendiente "req-1" expiró
		Cuando "u-42" se verifica
		Entonces se muestra una página que confirma el alta e invita a volver a la aplicación

	@FR-005 @BR-005
	Escenario: Código desde otro navegador
		Cuando se envía "493027" desde el navegador B
		Entonces se rechaza
		Y "u-42" sigue "pendiente"

	@FR-006 @BR-004
	Esquema del escenario: Código no válido
		Cuando desde el navegador A <situación>
		Entonces se rechaza con el mismo mensaje en todos los casos

		Ejemplos:
			| situación                                                    |
			| se envía "000000"                                            |
			| se envía "493027" a las 10:11 UTC                            |
			| se envía "493027" tras 5 códigos incorrectos                 |
			| se envía "493027" por segunda vez                            |

	@FR-007 @BR-004
	Escenario: Reenviar el código
		Cuando el visitante pide reenviar el código
		Entonces se envía un código nuevo a "ana@yimall.co"
		Y "493027" deja de ser válido

	@FR-008 @BR-004
	Escenario: Límite de envíos por correo
		Dado se enviaron 3 códigos a "ana@yimall.co" entre las 10:00 y las 10:10 UTC
		Cuando el visitante pide otro a las 10:11 UTC
		Entonces se muestra la misma pantalla
		Y no se envía ningún código
```

## Reglas de negocio aplicadas

- BR-003: sin verificar el correo no se puede iniciar sesión; las cuentas pendientes se conservan sin límite.
- BR-004: código de 6 dígitos, 10 minutos, un solo uso, 5 fallos y 3 envíos cada 15 minutos por correo de destino.
- BR-005: un alta nueva reemplaza a la pendiente creada por autorregistro y el código solo vale en el navegador que hizo el alta.
- BR-027: se llega al alta por «crear cuenta» o `prompt=create`; el alta no crea una sesión.

## Notas de UX/UI

Pantalla «Verificación del correo»: campo del código y opción de reenviar.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Código | 6 dígitos; 10 minutos; 5 fallos | Se guarda solo su hash |
| Contador de envíos | 3 en 15 minutos por correo de destino | Propio de este contexto |

## Fuera del alcance de esta historia

- Alta repetida con el mismo correo → [US-003](US-003-repeated-registration-and-rate-limit.md)
- Verificar un cambio de correo → [US-007](US-007-change-email.md)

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
