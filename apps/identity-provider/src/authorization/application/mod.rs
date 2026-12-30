//! Application layer of `authorization`: ports and use cases.

mod access_token_inspector;
mod administrator_authentication;
mod audit_trail;
mod authorize;
mod claims_parameter;
mod client_authentication;
mod client_call;
mod client_credentials;
mod client_crypto;
mod client_membership;
mod client_redirect;
mod code_exchange;
mod id_token_hint;
mod interaction;
mod introspection;
mod logout;
mod notices;
pub mod ports;
mod refresh_grant;
mod request_form;
mod request_object;
mod resume;
mod revocation;
mod suspension_sweep;
mod token;
mod token_administration;
mod token_issuer;
mod token_revocation;
mod user_claims;
mod userinfo;

pub use access_token_inspector::{AccessTokenInspector, AccessTokenInspectorPorts};
pub use administrator_authentication::AdministratorAuthentication;
pub use audit_trail::{outbox_message, record, record_rejection};
pub use authorize::{
	AuthorizeOutcome, PageRefusal, StartAuthorization, StartAuthorizationPorts,
	StartedAuthorization,
};
pub use claims_parameter::parse_claims;
pub use client_authentication::{
	ClientAuthError, ClientAuthenticator, ClientAuthenticatorPorts, MAX_ASSERTION_SECS,
	PresentedCredentials,
};
pub use client_call::ClientCall;
pub use client_credentials::{ClientCredentialsGrant, ClientCredentialsPorts};
pub use client_crypto::{ClientCrypto, ClientCryptoError};
pub use client_membership::ClientMembership;
pub use client_redirect::ClientRedirect;
pub use code_exchange::{CodeExchange, CodeExchangePorts};
pub use id_token_hint::{IdTokenHint, IdTokenHintError, IdTokenHints};
pub use interaction::PendingInteractions;
pub use introspection::{
	ActiveToken, Introspection, IntrospectionEndpoint, IntrospectionEndpointPorts,
	IntrospectionOutcome, IntrospectionPorts,
};
pub use logout::{Logout, LogoutEnd, LogoutPorts, LogoutStart};
pub use notices::RevocationNotices;
pub use refresh_grant::{RefreshGrant, RefreshGrantPorts};
pub use request_form::RequestForm;
pub use request_object::{RequestObjectError, RequestObjects};
pub use resume::{
	ResumeAuthorization, ResumeAuthorizationPorts, ResumeCall, ResumeOutcome, ReturningFrom,
};
pub use revocation::{revoke_access_token, revoke_scope};
pub use suspension_sweep::{SuspensionSweep, SweepReport};
pub use token::{
	GrantError, GrantHandler, GrantHandlers, GrantRequest, GrantType, TokenCall, TokenEndpoint,
	TokenEndpointPorts, TokenOutcome, TokenResponse,
};
pub use token_administration::{
	AdminError, AdminPage, AdminRequest, RawTokenFilter, TokenAdministration,
	TokenAdministrationPorts,
};
pub use token_issuer::{IssuedTokens, TokenGrant, TokenIssuer, UserGrant, record_issued};
pub use token_revocation::{RevocationOutcome, TokenRevocation, TokenRevocationPorts};
pub use user_claims::user_claim;
pub use userinfo::{UserInfo, UserInfoError, UserInfoPorts, UserInfoResponse};
