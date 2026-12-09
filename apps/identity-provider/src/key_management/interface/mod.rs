//! Adaptadores primarios de `key-management`.
//!
//! - HTTP (axum), en [`http`]: la publicación pública (`GET /jwks.json`,
//!   `GET /.well-known/openid-configuration`,
//!   `GET /.well-known/ssf-configuration`) y la API de administración
//!   autenticada (`GET /admin/keys`, `POST /admin/keys/{kid}/revoke`,
//!   `POST /admin/keys/rotate/{alg}`, `GET /admin/key-events`).
//!
//! Las interfaces internas de firma y descifrado no son HTTP: son casos de
//! uso en proceso (`application::SignPayload`,
//! `application::DecryptRequestObject`).

pub mod http;
