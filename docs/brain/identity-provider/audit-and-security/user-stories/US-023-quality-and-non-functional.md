# US-023 — Calidad y requisitos no funcionales

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-007 |
| Depende de | US-001, US-002, US-008, US-022 |

## Historia

**Como** administrador
**quiero** que el servicio de seguridad responda rápido, esté disponible, solo use TLS, no filtre secretos y respete los plazos de conservación
**para** que proteger el Identity Provider no lo haga más lento ni más vulnerable.

## Contexto

Requisitos transversales de la sección 14 del SPEC, en la línea de `consent-and-grants`. La consulta «¿IP bloqueada?» está en el camino de cada inicio de sesión, token y registro, por eso tiene el objetivo más exigente. La disponibilidad se verifica por análisis y la privacidad y la auditoría por inspección.

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad y requisitos no funcionales

	@NFR-001
	Escenario: Tiempo de respuesta de «¿IP bloqueada?»
		Dado una carga sostenida de 50 solicitudes por segundo de la consulta «¿IP bloqueada?»
		Cuando se mide el tiempo de respuesta en el servidor
		Entonces el percentil 95 es de 50 ms o menos

	@NFR-002
	Escenario: Tiempo de respuesta de la API de administración
		Dado una carga sostenida de 50 solicitudes por segundo a la API de administración
		Cuando se mide el tiempo de respuesta en el servidor
		Entonces el percentil 95 es de 200 ms o menos

	@NFR-003
	Escenario: Disponibilidad mensual
		Cuando se analiza la disponibilidad de un mes
		Entonces es de 99,9 % o más

	@NFR-004
	Escenario: Solo TLS
		Cuando se envía una petición por HTTP sin TLS
		Entonces no se obtiene ninguna respuesta del servicio de seguridad

	@NFR-005
	Escenario: Sin secretos en logs, auditoría ni errores
		Dado la ejecución completa de las pruebas de aceptación
		Cuando se buscan en logs, auditoría y respuestas de error valores de tokens, cookies, el secreto HMAC y las cabeceras de autorización de los streams
		Entonces no se encuentra ninguno

	@NFR-006
	Escenario: Retención de 90 días de la copia central
		Dado eventos guardados hace 30, 89 y 91 días
		Cuando se ejecuta la eliminación automática
		Entonces no queda ningún evento con más de 90 días

	@NFR-007
	Escenario: Auditoría propia indefinida e inmutable
		Cuando se inspecciona la configuración de la auditoría propia
		Entonces no existe política de expiración ni operación de modificación o borrado
```

## Reglas de negocio aplicadas

- BR-002: retención de 90 días de la copia central.
- BR-019: auditoría propia indefinida e inmutable.

## Notas de UX/UI

N/A — sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| — | — | Sección 14 del SPEC |

## Fuera del alcance de esta historia

- Otros objetivos de latencia → no definidos en el MVP.

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — se mide sobre las historias de las que depende.
- [x] **Negociable** — los métodos de medición se acuerdan con el equipo.
- [x] **Valiosa** — seguridad sin degradar el servicio.
- [x] **Estimable** — umbrales concretos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — cada criterio es una prueba, un análisis o una inspección.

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
