# US-024 — Reconocer la IP del cliente detrás del proxy

| Campo | Valor |
|---|---|
| Estado | `ready` (aprobada el 2027-01-01) |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-088, FR-089, FR-090, BR-029 |
| Depende de | [US-003](US-003-one-ip-many-accounts-detection-and-block.md), [US-008](US-008-blocked-ip-check-by-contexts.md) |

## Historia

**Como** operador
**quiero** que el Identity Provider reconozca la IP real de cada cliente detrás del proxy
**para** que los bloqueos frenen al atacante y no a todos los usuarios.

## Contexto

La IP sale hoy del socket y `X-Forwarded-For` se ignora. Con el proxy de [ADR-006](../../../../adr/ADR-006-serve-identity-ui-apart-from-the-oidc-engine-on-one-origin.md) todas las peticiones llegarían desde la IP del proxy. Esta historia va antes de ponerlo en producción. Afecta a todos los límites y bloqueos por IP: `authentication`, `authorization`, `client-registry` e `identity-and-accounts`.

## Criterios de aceptación

```gherkin
# language: es
Característica: IP del cliente

	@FR-088 @BR-029
	Escenario: Conexión del proxy de confianza
		Dado el proxy de confianza 10.0.0.2
		Cuando llega desde él una petición con la IP de cliente 203.0.113.7
		Entonces la auditoría y los límites usan 203.0.113.7

	@FR-088
	Escenario: Un atacante no bloquea a los demás
		Dado que 203.0.113.7 cumple la detección «una IP, muchas cuentas» a través del proxy
		Cuando 198.51.100.4 inicia sesión por el mismo proxy
		Entonces 203.0.113.7 recibe 429
		Y 198.51.100.4 es atendida

	@FR-089
	Escenario: Cabecera falsificada
		Dada una conexión directa desde 198.51.100.9, que no es de confianza
		Cuando trae una cabecera con la IP 203.0.113.7
		Entonces se usa 198.51.100.9

	@FR-089
	Escenario: Sin proxies configurados
		Dado que no hay proxies de confianza
		Cuando llega una petición con la cabecera
		Entonces se usa la IP del socket

	@FR-090
	Escenario: El proxy no indica la IP
		Dado el proxy de confianza 10.0.0.2
		Cuando envía un inicio de sesión sin una IP válida en la cabecera
		Entonces no se usa 10.0.0.2 como IP del cliente
		Y se responde 503
		Y el fallo queda en el log
```

## Reglas de negocio aplicadas

- BR-029: un solo punto de resolución; sin proxies de confianza por defecto.

## Notas de UX/UI

N/A — es una interfaz entre sistemas; las pantallas son de [`identity-web`](../../../identity-web/SPEC.md).

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Proxies de confianza | direcciones IP o rangos | configuración del operador |
| Cabecera | una sola IP | la fija el proxy |

## Fuera del alcance de esta historia

- Configurar el proxy → `identity-web`
- Límites globales de peticiones → [PROP-002](../proposals/PROP-002-global-rate-limits.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — dependencias listadas.
- [x] **Negociable** — describe la necesidad; los nombres de las rutas se fijan en el diseño.
- [x] **Valiosa** — entrega valor al actor.
- [x] **Estimable** — los casos de uso ya existen; cambia la forma de exponerlos.
- [x] **Pequeña** — cabe en una iteración.
- [x] **Comprobable** — todos los criterios se pueden verificar.

## Definición de listo

- [x] Traza a ≥1 requisito del SPEC y todos existen en el SPEC.
- [x] Los criterios de aceptación cubren el camino feliz, las alternativas y los errores o casos límite.
- [x] Ninguna pregunta abierta bloquea esta historia.
- [x] Las dependencias están identificadas.
- [x] Aprobada por el usuario o responsable de producto.

## Definición de terminado

- [ ] Todos los criterios de aceptación verificados.
- [ ] Pruebas automatizadas cubren los criterios de aceptación donde aplica.
- [ ] Matriz de trazabilidad del SPEC actualizada.
