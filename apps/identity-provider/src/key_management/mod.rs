//! Bounded context `key-management`: genera, custodia, publica y rota las
//! claves criptográficas del Identity Provider (programador de rotación y API
//! de administración incluidos). Módulo hermano de `client_registry` en el
//! mismo crate; no comparte tablas ni repositorios con él (ADR-002).

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
