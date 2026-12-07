# US-023 — Calidad, seguridad y conformidad con OpenID Connect

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | NFR-001, NFR-002, NFR-003, NFR-004, NFR-005, NFR-006, NFR-007, NFR-008, BR-023 |
| Depende de | US-001 a US-022 (se verifica sobre el contexto completo) |

## Historia

**Como** administrador
**quiero** que el servidor de autorización cumpla umbrales medibles de rendimiento, disponibilidad, seguridad y conformidad
**para** operarlo con confianza y que cualquier cliente OpenID Connect estándar funcione con él.

## Contexto

Esta historia agrupa los requisitos no funcionales transversales de la sección 14 del SPEC. Se verifican con pruebas de carga, análisis de disponibilidad, inspección del almacenamiento y los registros, y la suite de conformidad de la OpenID Foundation (planes «Basic OP», «Config OP» y «Dynamic OP»).

## Criterios de aceptación

```gherkin
# language: es
Característica: Calidad y conformidad

	@NFR-001
	Esquema del escenario: Rendimiento bajo carga
		Dado una carga sostenida de 100 solicitudes por segundo a "<endpoint>"
		Cuando se mide la latencia en el servidor
		Entonces el percentil 95 es menor o igual que 200 ms

		Ejemplos:
			| endpoint              |
			| el endpoint de token  |
			| la introspección      |
			| userinfo              |

	@NFR-002
	Escenario: Disponibilidad mensual
		Cuando se analiza la disponibilidad de un mes del endpoint de autorización, el de token, la introspección y userinfo
		Entonces cada uno estuvo disponible al menos el 99,9 % del mes

	@NFR-003
	Escenario: Refresh tokens solo como hash
		Dado que se emitieron 1000 refresh tokens en una ejecución de prueba
		Cuando se inspecciona el almacenamiento
		Entonces no aparece ninguno de los 1000 valores en claro

	@NFR-004
	Escenario: Sin secretos en auditoría, registros ni respuestas de administración
		Dado una ejecución de prueba completa que emite, refresca, revoca e introspecta tokens con todos los métodos de autenticación
		Cuando se buscan en la auditoría, los registros de operación y las respuestas de administración los valores de códigos, access tokens, ID tokens, refresh tokens, "client_secret", "client_assertion" y "code_verifier" usados
		Entonces hay 0 apariciones

	@NFR-005
	Esquema del escenario: Solo TLS
		Cuando un cliente se conecta sin TLS a "<endpoint>"
		Entonces la conexión se rechaza

		Ejemplos:
			| endpoint                         |
			| el endpoint de autorización      |
			| el endpoint de token             |
			| userinfo                         |
			| el endpoint de revocación        |
			| el endpoint de introspección     |
			| el endpoint de cierre de sesión  |
			| la API de administración         |

	@NFR-006
	Esquema del escenario: Conformidad con OpenID Connect
		Cuando se ejecuta el plan "<plan>" de la suite de conformidad de la OpenID Foundation contra un despliegue de prueba
		Entonces pasa el 100 % de las pruebas aplicables

		Ejemplos:
			| plan       |
			| Basic OP   |
			| Config OP  |
			| Dynamic OP |

	@NFR-007
	Escenario: Valores aleatorios con entropía suficiente
		Cuando se inspecciona la generación de códigos, refresh tokens, "jti" e identificadores de solicitud pendiente
		Entonces todos usan un generador criptográfico con al menos 128 bits de entropía

	@NFR-008 @BR-023
	Escenario: Conservación indefinida
		Cuando se inspecciona la configuración de retención de los eventos de auditoría y los registros de tokens
		Entonces no existe ninguna política de expiración
		Y no se borró ningún evento ni registro
```

## Reglas de negocio aplicadas

- BR-023: los registros de tokens y los eventos de auditoría se conservan indefinidamente.

## Notas de UX/UI

N/A — requisitos no funcionales.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Suite de conformidad | planes «Basic OP», «Config OP» y «Dynamic OP» | https://openid.net/certification/ |
| Prueba de carga | 100 solicitudes/s; p95 ≤ 200 ms | NFR-001 |

## Fuera del alcance de esta historia

- Comportamiento funcional de cada endpoint → US-001 a US-022

## Preguntas abiertas

- Ninguna bloquea esta historia. La conformidad completa (NFR-006) solo se puede ejecutar cuando estén resueltas OQ-002 y OQ-004, que bloquean otras historias (OQ-014 y OQ-017 se respondieron el 2026-12-06).

## Verificación INVEST

- [ ] **Independiente** — se verifica sobre el contexto completo; depende de US-001 a US-022.
- [x] **Negociable** — describe la necesidad, no la implementación.
- [x] **Valiosa** — da confianza operativa y compatibilidad con clientes estándar.
- [x] **Estimable** — los umbrales están definidos en el SPEC.
- [x] **Pequeña** — cabe en una iteración una vez entregadas las historias funcionales.
- [x] **Comprobable** — cada criterio tiene un umbral medible.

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
