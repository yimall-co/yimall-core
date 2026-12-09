//! Valores de las cabeceras de seguridad comunes de `audit-and-security`
//! (FR-030 a FR-033, BR-010). Son solo texto: libres de HTTP y de frameworks;
//! cada `interface` los aplica con su propio adaptador.

/// FR-030 (RFC 6797, 6.1): `Strict-Transport-Security`.
pub const STRICT_TRANSPORT_SECURITY: &str = "max-age=31536000; includeSubDomains";
/// FR-031: `X-Content-Type-Options`.
pub const X_CONTENT_TYPE_OPTIONS: &str = "nosniff";
/// FR-032: `Referrer-Policy`.
pub const REFERRER_POLICY: &str = "no-referrer";
/// FR-033: `Content-Security-Policy` mínima común; ninguna pantalla la relaja (FR-034).
pub const CONTENT_SECURITY_POLICY: &str = "frame-ancestors 'none'";
