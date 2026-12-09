//! Identity Provider de Yimall.
//!
//! Crate único con un módulo por bounded context más un `shared_kernel`
//! mínimo. La dirección de dependencias apunta hacia el dominio. El módulo
//! `app` es el composition root: cablea adaptadores, casos de uso y router.

pub mod app;
pub mod client_registry;
pub mod key_management;
pub mod outbox;
pub mod shared_kernel;
