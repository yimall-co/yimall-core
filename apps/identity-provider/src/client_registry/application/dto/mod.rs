//! DTOs de entrada y salida de los casos de uso del registro.

mod client_information;
mod registration_request;

pub use client_information::{ClientInformation, metadata_to_json};
pub use registration_request::RegistrationRequest;
