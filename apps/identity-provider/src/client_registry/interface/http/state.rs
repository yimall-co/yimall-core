//! Estado compartido del router: los casos de uso, en `Arc`.

use std::sync::Arc;

use crate::client_registry::application::ports::AdminAuthenticator;
use crate::client_registry::application::{
	DeleteClientRegistration, DemoteClient, GetClientConfiguration, GetClientDetail,
	IssueInitialAccessToken, ListAuditEvents, ListClients, PromoteClient, ReactivateClient,
	RegisterClient, RevokeClient, RevokeInitialAccessToken, RotateClientSecretByAdmin,
	SuspendClient, UpdateClientConfiguration,
};

/// Handlers de la aplicación y límite de cuerpo. Clonarlo es barato.
#[derive(Clone)]
pub struct AppState {
	pub register: Arc<RegisterClient>,
	pub get_configuration: Arc<GetClientConfiguration>,
	pub update_configuration: Arc<UpdateClientConfiguration>,
	pub delete_registration: Arc<DeleteClientRegistration>,
	pub issue_initial_token: Arc<IssueInitialAccessToken>,
	pub revoke_initial_token: Arc<RevokeInitialAccessToken>,
	pub list_clients: Arc<ListClients>,
	pub get_client_detail: Arc<GetClientDetail>,
	pub suspend_client: Arc<SuspendClient>,
	pub reactivate_client: Arc<ReactivateClient>,
	pub revoke_client: Arc<RevokeClient>,
	pub promote_client: Arc<PromoteClient>,
	pub demote_client: Arc<DemoteClient>,
	pub rotate_secret: Arc<RotateClientSecretByAdmin>,
	pub list_audit_events: Arc<ListAuditEvents>,
	/// Para las solicitudes mal formadas, que no llegan a un caso de uso.
	pub admin_authenticator: Arc<dyn AdminAuthenticator>,
	/// Tamaño máximo del cuerpo de una solicitud, en bytes (D-16).
	pub max_body_bytes: usize,
}
