//! Domain of `authorization`: aggregates, value objects, events and write
//! repositories. Free of frameworks, transport, storage and I/O; instants and
//! random bytes are handed in by the application.

mod access_token;
mod audit_event;
mod authentication;
mod authorization_code;
mod claims;
mod client_assertion;
mod error;
mod events;
mod identifiers;
mod logout_request;
mod parameters;
mod pending_request;
mod pkce;
mod rate_limit;
mod refresh_family;
mod repositories;
mod resource;
mod revocation;
mod scope;
mod secrets;

pub use access_token::{
	ACCESS_TOKEN_SECS, AccessToken, AccessTokenData, AccessTokenOrigin, Audience, ID_TOKEN_SECS,
	NewAccessToken, TokenSubject,
};
pub use audit_event::{
	AdminOperation, AuditContext, AuditEvent, AuditFact, RejectionReason, TokenFilter,
};
pub use authentication::{AccountState, Acr, Amr, UserAuthentication};
pub use authorization_code::{
	AUTHORIZATION_CODE_SECS, AuthorizationCode, AuthorizationCodeData, RedemptionError,
};
pub use claims::{RequestedClaim, RequestedClaims};
pub use client_assertion::UsedAssertion;
pub use error::{InvalidValue, ProtocolError};
pub use events::{IssuedToken, RevokedToken, TokenEvent, TokenKind};
pub use identifiers::{ClientId, FamilyId, Jti, Nonce, RedirectUri, SessionId, State, Subject};
pub use logout_request::{LogoutRequest, LogoutRequestData};
pub use parameters::{
	MAX_LOGIN_HINT_CHARS, MAX_REQUEST_OBJECT_BYTES, MAX_STATE_CHARS, MaxAge, Prompt, PromptSet,
};
pub use pending_request::{
	AuthenticationGap, AuthenticationProgress, NoUserOutcome, PENDING_REQUEST_SECS,
	PendingAuthorizationRequest, PendingError, PendingRequestData, RequestParameters,
};
pub use pkce::{CodeChallenge, CodeVerifier};
pub use rate_limit::{AttemptKey, BLOCK_SECS, FAILURE_WINDOW_SECS, MAX_FAILURES, TokenAttempts};
pub use refresh_family::{
	NewRefreshFamily, REFRESH_FAMILY_SECS, RefreshError, RefreshFamily, RefreshFamilyData,
};
pub use repositories::{
	AccessTokenRepository, AuditRepository, AuthorizationCodeRepository, LogoutRequestRepository,
	PendingRequestRepository, RefreshFamilyRepository, TokenAttemptRepository,
	UsedAssertionRepository,
};
pub use resource::{ResourceCatalog, ResourceServer, ResourceSet, ResourceUri};
pub use revocation::{Revocation, RevocationCause, RevocationScope, TokenLinks};
pub use scope::{Scope, ScopeSet};
pub use secrets::{
	AuthorizationCodeValue, BrowserBinding, BrowserBindingHash, CodeHash, PendingRequestHash,
	PendingRequestId, RefreshTokenHash, RefreshTokenValue,
};
