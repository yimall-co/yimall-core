# US-008 — Avisos de ciclo de vida de cuentas

| Campo | Valor |
|---|---|
| Estado | `ready` |
| SPEC | [SPEC.md](../SPEC.md) |
| Requisitos cubiertos | FR-038, FR-039, FR-043, BR-007 |
| Depende de | US-005 |

## Historia

**Como** usuario final
**quiero** que, cuando mi cuenta se borre, desaparezcan las concesiones que di a aplicaciones de terceros, y que se conserven si solo se desactiva
**para** que no queden datos de mis autorizaciones tras borrar la cuenta y no tener que repetir los consentimientos si la reactivo.

## Contexto

`identity-and-accounts` avisa los cambios de estado de cuenta (FR-049 de `identity-and-accounts`) y los reintenta hasta que el receptor los confirma (BR-019 de `identity-and-accounts`). Una cuenta `borrada` pierde todas sus concesiones; mientras está `desactivada` o `en borrado` se conservan, aunque no se usan porque `authorization` rechaza la cuenta (BR-007). Los tokens ya los revoca `authorization` por la baja (FR-107 de `authorization`), así que aquí no se envía aviso de revocación. Un aviso repetido que ya se aplicó se confirma sin volver a aplicarlo (FR-043). La eliminación queda en la auditoría (US-010).

Cambio exigido en `identity-and-accounts` (sección 16 del SPEC): incluir a `consent-and-grants` en los avisos de FR-049 y BR-019 de ese contexto.

## Criterios de aceptación

```gherkin
# language: es
Característica: Avisos de ciclo de vida de cuentas

	Antecedentes:
		Dado la concesión de "7f3c…" para "app-fletes" con scopes "openid profile email"
		Y la concesión de "7f3c…" para "app-mapas" con scopes "openid profile"
		Y la concesión de "a91d…" para "app-fletes" con scopes "openid"

	@FR-038 @BR-007
	Escenario: Cuenta borrada elimina todas sus concesiones
		Cuando "identity-and-accounts" avisa que la cuenta "7f3c…" pasó a "borrada"
		Entonces no queda ninguna concesión de "7f3c…"
		Y la concesión de "a91d…" para "app-fletes" no cambia
		Y el aviso se confirma

	@FR-039 @BR-007
	Esquema del escenario: Cuenta desactivada o en borrado conserva sus concesiones
		Cuando "identity-and-accounts" avisa que la cuenta "7f3c…" pasó a "<estado>"
		Entonces las concesiones de "7f3c…" para "app-fletes" y "app-mapas" no cambian
		Y el aviso se confirma

		Ejemplos:
			| estado      |
			| desactivada |
			| en borrado  |

	@FR-043
	Escenario: Aviso repetido de cuenta borrada
		Dado que ya se aplicó el aviso de que la cuenta "7f3c…" pasó a "borrada"
		Cuando "identity-and-accounts" repite ese aviso
		Entonces el aviso se confirma
		Y no se vuelve a aplicar
```

## Reglas de negocio aplicadas

- BR-007: cuenta `borrada` pierde todas sus concesiones; `desactivada` o `en borrado` las conserva.

## Notas de UX/UI

N/A — interfaz entre sistemas, sin pantalla.

## Datos e interfaces

| Campo / endpoint / mensaje | Validación / formato | Notas |
|---|---|---|
| Aviso de estado de cuenta (entrada) | `sub`, nuevo estado (`borrada`, `desactivada`, `en borrado`) | FR-049 de `identity-and-accounts`; se confirma al aplicarse |

## Fuera del alcance de esta historia

- Revocación de tokens por la baja → FR-107 de `authorization`
- Evento de auditoría de la eliminación → [US-010](US-010-audit-trail-and-admin-query.md)
- Avisos de ciclo de vida de clientes → [US-009](US-009-client-lifecycle-notices.md)

## Preguntas abiertas

- ninguna

## Verificación INVEST

- [x] **Independiente** — depende de US-005 (existen concesiones), listada; requiere el cambio en `identity-and-accounts` listado en el contexto.
- [x] **Negociable** — describe la regla, no la implementación.
- [x] **Valiosa** — cumple el borrado de datos del usuario y evita repetir consentimientos.
- [x] **Estimable** — regla acotada.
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
