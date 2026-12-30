//! `consent-and-grants`: what a user allows a third party client to do, and
//! for how long it stays allowed.
//!
//! `authorization` asks for a decision before it issues a code. If the user
//! has to be asked, the browser visits the consent screen; what the user
//! accepts is kept as one grant per user and client until somebody revokes it.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod interface;
