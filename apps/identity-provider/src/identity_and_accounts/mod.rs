//! Bounded context `identity-and-accounts`: cuentas de usuario, perfil,
//! credenciales y verificación del correo del Identity Provider. Módulo
//! hermano de `key_management` y `audit_and_security` en el mismo crate; no
//! comparte tablas, repositorios ni tipos con ellos (ADR-002): el esquema
//! PostgreSQL propio es `idp_identity_and_accounts`.
//!
//! T-01 (US-004) entregó la fundación: validación de perfil y contraseña,
//! puertos, `UnitOfWork`, adaptadores en memoria y PostgreSQL y el router
//! HTTP. T-02 (US-001 a US-003) añade el agregado `Account`, la verificación
//! del correo, los repositorios y las rutas del alta.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
