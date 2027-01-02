# US-015 — Proteger mis credenciales en el navegador

| Campo | Valor |
| --- | --- |
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-059, FR-060, FR-061, FR-062, FR-063, NFR-003, NFR-004, NFR-006, NFR-007, BR-003 |
| Depende de | US-001 a US-013 |

## Historia

**Como** usuario final
**quiero** que mis contraseñas y códigos no salgan de la página
**para** confiar en la pantalla donde los escribo.

## Contexto

Historia transversal con los requisitos de seguridad, carga y disponibilidad. Cada componente se comprueba con la CSP de producción.

## Criterios de aceptación

```gherkin
# language: es
Característica: Protección en el navegador

	@FR-059 @BR-003
	Escenario: Sin secretos guardados
		Dados los flujos completos con la contraseña "Camion#2026"
		Cuando se buscan contraseñas, códigos, secretos y tokens en el almacenamiento, las URL y la consola
		Entonces hay 0 apariciones

	@FR-060
	Escenario: Sin terceros
		Cuando se recorren todos los flujos
		Entonces todas las peticiones van al mismo origen, salvo el logo de la aplicación en el consentimiento

	@FR-061
	Escenario: Token CSRF
		Cuando la interfaz envía un cambio que no es una excepción de FR-061
		Entonces la petición lleva el token CSRF vigente

	@FR-061
	Escenario: Rutas sin token CSRF
		Cuando la interfaz envía un registro, verifica el correo, pide otro código o cancela un borrado
		Entonces la petición no lleva token CSRF

	@FR-062
	Escenario: Token CSRF rechazado
		Cuando el motor rechaza el token
		Entonces la interfaz pide uno nuevo
		Y ofrece repetir el envío

	@FR-063
	Escenario: Cabeceras comunes
		Cuando se pide cualquier archivo de la interfaz
		Entonces la respuesta lleva las cabeceras de FR-030 a FR-033 de "audit-and-security"

	@NFR-003
	Escenario: CSP estricta
		Cuando se pide una pantalla
		Entonces su CSP no permite scripts en línea, "unsafe-eval" ni marcos
		Y solo la de "/consent/requests" admite imágenes "https" de otros orígenes
		Y los flujos no producen violaciones

	@NFR-004
	Escenario: Carga del inicio de sesión
		Cuando se mide la carga del inicio de sesión
		Entonces el LCP en móvil es de 2,5 s o menos
		Y el JavaScript comprimido pesa 150 KB o menos

	@NFR-006
	Escenario: Disponibilidad
		Cuando se analiza un mes en producción
		Entonces la disponibilidad es de 99,9 % o más

	@NFR-007
	Escenario: Solo TLS
		Cuando se pide una pantalla por HTTP sin TLS
		Entonces no se entrega su contenido
```

## Reglas de negocio aplicadas

- BR-003: sin tokens en la interfaz; los secretos que muestra viven solo en memoria.

## Notas de UX/UI

N/A — sin pantalla propia.

## Datos e interfaces

| Dato / operación | Validación | Notas |
| --- | --- | --- |
| CSP y cabeceras | BR-010 de `audit-and-security` | las pone el proxy |

## Fuera del alcance de esta historia

- Cabeceras de la API → contextos del motor

## Preguntas abiertas

Ninguna.
