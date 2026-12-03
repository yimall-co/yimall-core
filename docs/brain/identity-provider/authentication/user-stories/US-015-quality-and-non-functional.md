# US-015 — Cumplir los requisitos de calidad del servicio de autenticación

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-007, NFR-008, NFR-009, NFR-010, NFR-011, BR-012, BR-020, BR-021, BR-028 |
| Depende de | [US-001](US-001-authorization-contract.md) a [US-011](US-011-security-notifications.md), [US-013](US-013-audit-trail-and-admin-query.md), [US-014](US-014-fail-closed-dependencies.md) |

## Historia

**Como** usuario final
**quiero** que el inicio de sesión sea rápido, esté disponible, sea accesible en español, funcione sin JavaScript y proteja mis secretos
**para** poder entrar en las aplicaciones de Trucker en cualquier momento y con cualquier navegador sin exponer mi cuenta.

## Contexto

Historia transversal que agrupa los requisitos no funcionales de la sección 14 del SPEC. Se verifica sobre las pantallas y flujos de las demás historias. Las pantallas son HTML servido por el Identity Provider, solo en español y sin JavaScript (BR-021). NFR-006 usa la medida de BR-028: diferencia de p95 ≤ 50 ms en 1.000 intentos de cada caso. La página de verificación de dispositivo ([US-012](US-012-device-verification-page.md)) queda incluida en NFR-008, NFR-009 y NFR-011 cuando deje de estar bloqueada por OQ-005.

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad del servicio de autenticación

	@NFR-001
	Escenario: Tiempo de respuesta al enviar credenciales
		Dado una carga sostenida de 50 solicitudes por segundo de envío de credenciales
		Cuando se mide la respuesta, incluida la verificación en "identity-and-accounts"
		Entonces el p95 es menor o igual a 500 ms

	@NFR-002
	Escenario: Tiempo de respuesta sin verificar credenciales
		Dado una carga sostenida de 50 solicitudes por segundo de SSO, selección de cuenta y formularios
		Cuando se mide la respuesta
		Entonces el p95 es menor o igual a 200 ms

	@NFR-003
	Escenario: Disponibilidad mensual
		Cuando se analiza la disponibilidad de un mes
		Entonces es al menos del 99,9 %

	@NFR-004
	Escenario: Solo TLS
		Cuando se hace una petición por HTTP sin TLS a cualquier pantalla
		Entonces no se sirve ninguna respuesta por HTTP sin TLS

	@NFR-005
	Escenario: Atributos y entropía de la cookie de sesión
		Cuando se inspeccionan las cookies de sesión y la generación de "sid", valores de cookie, códigos y secretos
		Entonces el 100 % de las cookies de sesión usan "__Host-", "HttpOnly", "Secure" y "SameSite=Lax"
		Y "sid" y los valores de cookie tienen al menos 128 bits de entropía de un generador criptográfico

	@NFR-006 @BR-012 @BR-028
	Escenario: Tiempo equivalente para cuenta inexistente y contraseña incorrecta
		Dado 1.000 intentos con "nadie@trucker.co" y 1.000 intentos con "ana@trucker.co" y una contraseña incorrecta
		Cuando se comparan los p95 de ambos casos
		Entonces la diferencia es menor o igual a 50 ms

	@NFR-007
	Escenario: Sin secretos en logs ni auditoría
		Dado se ejecutaron las pruebas de aceptación con la contraseña "Camion#2026", el TOTP "492039" y códigos por correo
		Cuando se buscan contraseñas, códigos, secretos TOTP, códigos de respaldo y valores de cookie en logs y auditoría
		Entonces hay 0 apariciones

	@NFR-008
	Escenario: Accesibilidad WCAG 2.2 AA
		Cuando se revisan todas las pantallas manualmente y con una herramienta automática
		Entonces hay 0 incumplimientos de nivel AA

	@NFR-009 @BR-021
	Escenario: Pantallas en español
		Cuando se inspeccionan los textos de todas las pantallas
		Entonces el 100 % está en español

	@NFR-010 @BR-020
	Escenario: Auditoría inmutable e indefinida
		Cuando se inspeccionan el almacenamiento y la configuración de la auditoría
		Entonces no existe ninguna política de expiración
		Y 0 eventos se pueden borrar o modificar

	@NFR-011 @BR-021
	Escenario: CSRF, CSP y funcionamiento sin JavaScript
		Dado un navegador con JavaScript desactivado
		Cuando se completan el inicio de sesión, el segundo factor, la inscripción, la recuperación y el cierre de sesión
		Entonces todos los flujos terminan correctamente
		Y el 100 % de los formularios tiene protección CSRF
		Y la Content Security Policy no permite scripts en línea
```

## Reglas de negocio aplicadas

- BR-012 y BR-028: tiempo equivalente medido como diferencia de p95 ≤ 50 ms en 1.000 intentos.
- BR-020: la auditoría se conserva indefinidamente.
- BR-021: HTML servido por el Identity Provider, solo en español y sin JavaScript.

## Notas de UX/UI

Aplica a todas las pantallas de la sección 9 del SPEC.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Cookie de sesión | `__Host-`, `HttpOnly`, `Secure`, `SameSite=Lax` | NFR-005 |
| `sid`, cookies, códigos, secretos | generador criptográfico; ≥ 128 bits para `sid` y cookies | NFR-005 |

## Fuera del alcance de esta historia

- Comportamiento funcional de cada pantalla → historias US-001 a US-014

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — sus dependencias están listadas; se verifica sobre las demás historias.
- [x] **Negociable** — fija umbrales, no la implementación.
- [x] **Valiosa** — el servicio es rápido, disponible, accesible y seguro.
- [x] **Estimable** — cada umbral es medible.
- [x] **Pequeña** — cabe en una iteración como trabajo de verificación.
- [x] **Comprobable** — cada criterio tiene medida y método.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto (división MVP aprobada el 2026-11-26).

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
