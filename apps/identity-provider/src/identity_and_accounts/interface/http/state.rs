//! Estado compartido del router: los casos de uso y puertos, en `Arc`.

use std::sync::Arc;

use crate::identity_and_accounts::application::ports::AdminAuthenticator;
use crate::identity_and_accounts::application::{
	LegalDocuments, ManageAccountLifecycle, ManageAdminRole, QueryAccountAuditEvents,
	RegisterAccount, ResendVerificationCode, VerifyEmail,
};

/// Casos de uso del router y límite de cuerpo. Clonarlo es barato.
#[derive(Clone)]
pub struct IdentityHttpState {
	/// Autenticación de la API de administración.
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// Consulta de la auditoría de cuentas (US-022).
	pub query_audit_events: Arc<QueryAccountAuditEvents>,
	/// Otorgar y retirar el rol `admin` (US-018).
	pub manage_admin_role: Arc<ManageAdminRole>,
	/// Desactivar, reactivar, borrar y cancelar el borrado (US-021).
	pub manage_account_lifecycle: Arc<ManageAccountLifecycle>,
	/// Autorregistro (US-001, US-003).
	pub register_account: Arc<RegisterAccount>,
	/// Verificación del correo (US-002).
	pub verify_email: Arc<VerifyEmail>,
	/// Reenvío del código (US-002).
	pub resend_code: Arc<ResendVerificationCode>,
	/// Enlaces de los términos y la política de datos (FR-142).
	pub legal_documents: Arc<LegalDocuments>,
	/// Tamaño máximo del cuerpo de una solicitud, en bytes.
	pub max_body_bytes: usize,
}
