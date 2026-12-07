# ADR-001: Adoptar Rust como lenguaje predominante para servicios backend

| Campo | Valor |
| --- | --- |
| Estado | Aceptado |
| Fecha | 2026-12-07 |
| Propietario | `briancastro-bc` |
| Interesados | — |
| Sustituye a | — |
| Sustituido por | — |
| Relacionado | `identity-provider` (`client-registry`, `key-management`, `identity-and-accounts`, `authentication`, `consent-and-grants`, `authorization`), `resource-server`, `trucker`, [AUDIT-001](../audit/AUDIT-001-arquitectura-inicial.md), [ADR-003](ADR-003-use-seaorm-in-rust-backend-services.md) |

## Contexto

Yimall se construye como un ecosistema multi-aplicación que abarca servicios críticos de identidad y seguridad (`identity-provider` OAuth 2.0 / OpenID Connect), servidores de recursos (`resource-server`) y verticales de negocio (`trucker`, marketplace). Hasta ahora la gobernanza global dejaba abierto el stack por aplicación sin fijar un lenguaje backend predeterminado, pese a que `identity-provider` ya se desarrolla en Rust. Si no se define un estándar de lenguaje backend, cada nueva aplicación podría fragmentar el ecosistema con distintos runtimes, herramientas, prácticas de seguridad y modelos de concurrencia.

### Impulsores de la decisión

- Seguridad de memoria, tipado fuerte y confiabilidad en tiempo de compilación para dominios críticos como OAuth 2.0 / OIDC y servicios core.
- Rendimiento concurrente predecible y baja latencia bajo carga sin pausas de recolección de basura ni bloqueo innecesario de hilos.
- Capacidad expresiva del sistema de tipos para hacer cumplir fronteras e invariantes de DDD Hexagonal (*Value Objects*, errores de dominio tipados, ausencia de valores nulos implícitos).

## Opciones consideradas

### Opción 1: Elección libre de lenguaje por aplicación (status quo)

- Ventajas: máxima flexibilidad inicial por servicio.
- Desventajas: fragmenta librerías compartidas, estándares de revisión, observabilidad y garantías de seguridad entre proyectos correlacionados.
- Resultado: descartada porque impide consolidar reutilización arquitectónica y garantías uniformes de calidad en el backend.

### Opción 2: Node.js con TypeScript como lenguaje predominante de backend

- Ventajas: alta familiaridad previa del equipo en desarrollo web y amplio ecosistema de paquetes.
- Desventajas: el tipado desaparece en tiempo de ejecución, depende de recolección de basura y ofrece menores garantías nativas de seguridad de memoria y concurrencia intensiva para componentes críticos como criptografía y autorización.
- Resultado: descartada porque no brinda el nivel de seguridad estática ni predictibilidad de rendimiento requeridos por el núcleo backend y el IdP.

### Opción 3: Rust como lenguaje predominante para servicios backend

- Ventajas: garantías de seguridad de memoria y ausencia de carreras de datos verificadas por el compilador, tipado algebraico ideal para modelar invariantes DDD, latencia predecible y bajo consumo de recursos en producción.
- Desventajas: curva de aprendizaje más pronunciada y tiempos de compilación superiores frente a lenguajes interpretados o con JIT.
- Resultado: elegida.

## Decisión

Adoptaremos **Rust** como lenguaje de programación predominante y estándar por defecto para todos los servicios y servidores backend del ecosistema Yimall. Cualquier excepción para emplear un lenguaje distinto en un servicio backend deberá justificarse y aprobarse previamente mediante un nuevo ADR.

## Consecuencias

### Positivas

- Uniformidad tecnológica en los servicios backend del ecosistema.
- Eliminación en tiempo de compilación de clases enteras de errores de memoria y concurrencia.
- Alineación directa entre el sistema de tipos de Rust y los bloques tácticos de DDD Hexagonal.

### Negativas / compromisos

- Mayor inversión de tiempo inicial al modelar *lifetimes* y *ownership*.
- Tiempos de compilación más largos en comparación con Node.js / TypeScript.

### Riesgos

- Incremento en tiempos de compilación y fricción por el rigor del compilador a medida que crezcan los crates → **Mitigación**: aplicación uniforme de linters estrictos (`clippy`, `rustfmt`, prohibición de `unsafe`) y uso de caché de compilación en BuildKit y pipelines de construcción.

## Cumplimiento

- Todo nuevo servicio o servidor backend bajo `apps/` debe implementarse en Rust, salvo que exista un ADR aceptado que autorice explícitamente una excepción.
- El código de producción en servicios Rust no debe contener bloques `unsafe` y debe cumplir `rustfmt` y `clippy` sin advertencias.
- El cumplimiento se verifica mediante revisión humana obligatoria de cambios y PRs antes de su aprobación.

## Notas

| Campo | Valor |
| --- | --- |
| Versión | 0.2 |
| Autor | `briancastro-bc` |

### Preguntas abiertas

- Ninguna.

### Puntos de acción

- Ninguno registrado.

### Historial de cambios

| Versión | Fecha | Cambio |
| --- | --- | --- |
| 0.1 | 2026-12-07 | Propuesta inicial |
| 0.2 | 2026-12-07 | Aceptación |
