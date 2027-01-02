# US-001 — Seguir los pasos que indica el motor

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-001, FR-002, FR-003, FR-004, FR-005, FR-006, FR-007, FR-008, FR-009, FR-010, BR-001, BR-002, BR-004 |
| Depende de | US-021 de `authentication` |

## Historia

**Como** visitante
**quiero** que cada pantalla muestre el paso que corresponde y me explique los problemas
**para** terminar lo que empecé en la aplicación sin quedar perdido.

## Contexto

Es la base de todas las pantallas de acceso. El motor responde el paso vigente de la solicitud pendiente y la interfaz lo dibuja. También fija cómo se muestran los errores comunes.

## Criterios de aceptación

```gherkin
# language: es
Característica: Pasos de una solicitud pendiente

	@FR-001 @BR-001
	Escenario: Mostrar el paso vigente
		Dada la solicitud pendiente "req-1" cuyo paso es "login"
		Cuando el navegador abre "/signin/requests/req-1"
		Entonces se muestra el inicio de sesión

	@FR-001
	Escenario: Recargar a mitad del flujo
		Dada la solicitud "req-1" en espera del segundo factor
		Cuando la persona recarga la página
		Entonces se muestra el paso que responde el motor

	@FR-002
	Escenario: Volver a la aplicación
		Cuando el motor responde la dirección de retorno "/authorize/resume/req-1"
		Entonces el navegador abre esa dirección
		Y no se muestra otra pantalla

	@FR-003 @BR-002
	Escenario: Dirección de retorno de otro origen
		Cuando el motor responde la dirección de retorno "https://otro.example/x"
		Entonces se muestra la pantalla de error
		Y el navegador no sale del origen

	@FR-004
	Escenario: Solicitud expirada o desconocida
		Dada una solicitud que expiró
		Cuando el navegador abre su pantalla
		Entonces se muestra un error que invita a volver a la aplicación

	@FR-005
	Escenario: El motor no responde
		Dado que el motor no responde
		Cuando pasan 10 segundos
		Entonces se avisa del problema y se ofrece reintentar

	@FR-006
	Escenario: Doble envío
		Dado un envío en curso
		Cuando la persona pulsa otra vez "Continuar"
		Entonces el motor recibe una sola petición

	@FR-007
	Escenario: Campos rechazados
		Cuando el motor rechaza dos campos
		Entonces cada uno muestra su error al lado
		Y el foco va al primero

	@FR-008
	Escenario: Demasiados intentos
		Cuando el motor responde 429 con "Retry-After: 300"
		Entonces se muestra que faltan 5 minutos
		Y el envío queda deshabilitado hasta entonces

	@FR-009 @BR-004
	Escenario: Navegador sin JavaScript
		Dado un navegador con JavaScript desactivado
		Cuando abre cualquier pantalla
		Entonces ve un aviso de que JavaScript es necesario

	@FR-010
	Escenario: Identificador de correlación
		Cuando el motor responde un error con el identificador "c0ffee01"
		Entonces la pantalla de error muestra "c0ffee01"
```

## Reglas de negocio aplicadas

- BR-001: el motor decide el paso y valida; la interfaz solo ayuda.
- BR-002: interfaz y motor en el mismo origen.
- BR-004: las pantallas requieren JavaScript.

## Notas de UX/UI

Estados: cargando, paso, error con reintento y error final. El aviso de espera no usa solo color.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| Paso vigente | respuesta del motor | FR-111 de `authentication` |
| `Retry-After` | segundos | — |

## Fuera del alcance de esta historia

- El contenido de cada paso → US-002 a US-008

## Preguntas abiertas

Ninguna.
