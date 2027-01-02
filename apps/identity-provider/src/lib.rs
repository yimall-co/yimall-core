//! Identity Provider de Yimall.
//!
//! Crate único con un módulo por bounded context más un `shared_kernel`
//! mínimo. La dirección de dependencias apunta hacia el dominio. El módulo
//! `app` es el composition root: cablea adaptadores, casos de uso y router.

// Los logs pasan por `tracing` (IDP-ADR-002).
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

pub mod app;
pub mod audit_and_security;
pub mod authentication;
pub mod authorization;
pub mod client_registry;
pub mod consent_and_grants;
pub mod identity_and_accounts;
pub mod key_management;
pub mod outbox;
pub mod shared_kernel;
pub mod smtp;
