//! Adaptadores de `key-management`: implementan los puertos de la capa de
//! aplicación y del dominio. Sin reglas de negocio.

pub mod admin_auth;
pub mod administrator_acl;
pub mod config;
pub mod crypto;
pub mod memory;
pub mod postgres;
mod scheduler;

pub use scheduler::{SchedulerHandle, spawn_rotation_scheduler};
