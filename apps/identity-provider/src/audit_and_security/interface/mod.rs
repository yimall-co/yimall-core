//! Adaptadores primarios de `audit-and-security`.
//!
//! - HTTP (axum), en [`http`]: la API de administración autenticada
//!   (`GET /admin/security-events`) y las cabeceras de seguridad comunes de
//!   toda respuesta del Identity Provider (US-010).

pub mod http;
