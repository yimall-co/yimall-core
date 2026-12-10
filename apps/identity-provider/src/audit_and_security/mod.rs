//! Bounded context `audit-and-security`: copia central de los eventos de
//! seguridad de los seis contextos de origen, consulta unificada para el
//! administrador y cabeceras de seguridad comunes. Módulo hermano de
//! `client_registry` y `key_management` en el mismo crate; no comparte tablas
//! ni repositorios con ellos (ADR-002): se integra solo por el outbox
//! (ADR-004).
//!
//! T-01 cubre la fundación: ingesta idempotente (US-001), consulta unificada
//! (US-002) y cabeceras comunes (US-010). T-02 añade las cuatro detecciones y
//! las alertas (US-003 en su parte de detección, US-004, US-005) y su consulta
//! (US-006). T-05 añade el formato SET, su firma con reintentos y la
//! generación de las seis señales (US-014 a US-018). Entrega push/poll y
//! auditoría propia llegan en las tareas siguientes.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
