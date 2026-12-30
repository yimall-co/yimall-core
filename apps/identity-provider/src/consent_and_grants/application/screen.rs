//! The consent screen: what it shows and what the user decides (US-003 to
//! US-006). Nothing is saved unless every dependency answered (FR-045).

use std::sync::Arc;

use super::audit_trail::{record, record_changes};
use super::ports::{
	BrowserSessions, Client, ClientDirectory, Clock, ConsentRecordQueries, GrantQueries,
	PendingRequest, PendingRequests, PresentedCookies, UnitOfWork,
};
use crate::consent_and_grants::domain::{
	Actor, AuditEvent, ConsentOutcome, ConsentRecord, Grant, GrantKey, Permissions, RequestContext,
	RequestId,
};
use crate::shared_kernel::DomainError;

/// What the browser presents.
#[derive(Debug, Clone)]
pub struct ScreenCall {
	/// The identifier of the pending request, as received.
	pub id: String,
	pub cookies: PresentedCookies,
	pub context: RequestContext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UserDecision {
	Accept,
	Reject,
}

/// Why the error page is shown. For the operation log: the page itself is the
/// same for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenRefusal {
	/// FR-011: it does not exist, expired, was answered or has no user yet.
	UnusableRequest,
	/// FR-012.
	NoSessionOfTheUser,
	/// Decision C-20: the screen, or the decision, was of another user.
	OtherUser,
	/// FR-022.
	ClientNotActive,
	/// FR-045.
	Unavailable,
}

impl ScreenRefusal {
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::UnusableRequest => "unusable_request",
			Self::NoSessionOfTheUser => "no_session_of_the_user",
			Self::OtherUser => "other_user",
			Self::ClientNotActive => "client_not_active",
			Self::Unavailable => "unavailable",
		}
	}
}

impl From<DomainError> for ScreenRefusal {
	fn from(_: DomainError) -> Self {
		Self::Unavailable
	}
}

/// What the user must see before deciding (FR-013 to FR-016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenView {
	pub client: Client,
	pub to_accept: Permissions,
	/// To send back with the decision (decision C-20).
	pub shown_to: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenOutcome {
	Show(Box<ScreenView>),
	/// Back to `authorization`.
	Return(String),
}

pub struct ConsentScreenPorts {
	pub pending: Arc<dyn PendingRequests>,
	pub sessions: Arc<dyn BrowserSessions>,
	pub clients: Arc<dyn ClientDirectory>,
	pub grants: Arc<dyn GrantQueries>,
	pub records: Arc<dyn ConsentRecordQueries>,
	pub uow: Arc<dyn UnitOfWork>,
	pub clock: Arc<dyn Clock>,
}

pub struct ConsentScreen {
	ports: ConsentScreenPorts,
}

/// A request whose browser and client were checked.
struct Checked {
	id: RequestId,
	key: GrantKey,
	request: PendingRequest,
	client: Client,
}

impl Checked {
	/// FR-005, FR-006, BR-002.
	fn asked(&self) -> Permissions {
		let PendingRequest {
			requested,
			prompt_consent,
			..
		} = &self.request;
		if self.client.first_party {
			requested.clone()
		} else {
			requested.asked_by_third_party(*prompt_consent)
		}
	}
}

impl ConsentScreen {
	pub fn new(ports: ConsentScreenPorts) -> Self {
		Self { ports }
	}

	/// `GET`: it changes nothing.
	pub async fn show(&self, call: &ScreenCall) -> Result<ScreenOutcome, ScreenRefusal> {
		let checked = self.check(call).await?;
		let decided = self
			.ports
			.records
			.find(&checked.id.hash())
			.await?
			.filter(|record| record.is_alive_at(self.ports.clock.now()));
		if let Some(record) = decided {
			return self.decided(&checked, &record);
		}
		let asked = checked.asked();
		let to_accept = if checked.client.first_party {
			Permissions::default()
		} else if checked.request.prompt_consent {
			asked
		} else {
			let granted = self.ports.grants.find(&checked.key).await?;
			match granted {
				Some(grant) => asked.missing_from(grant.permissions()),
				None => asked,
			}
		};
		// Decision C-05: consented meanwhile, or no longer needed.
		if to_accept.is_empty() {
			return Ok(ScreenOutcome::Return(
				self.ports.pending.decide_again_location(&checked.id),
			));
		}
		Ok(ScreenOutcome::Show(Box::new(ScreenView {
			shown_to: checked.id.shown_to(&checked.key.sub),
			client: checked.client,
			to_accept,
		})))
	}

	/// The first decision of a request is final (FR-023). `shown_to` is the one
	/// of the [`ScreenView`] that the user saw.
	pub async fn decide(
		&self,
		call: &ScreenCall,
		shown_to: &str,
		decision: UserDecision,
	) -> Result<ScreenOutcome, ScreenRefusal> {
		let checked = self.check(call).await?;
		let Checked { id, key, .. } = &checked;
		if shown_to != id.shown_to(&key.sub) {
			return Err(ScreenRefusal::OtherUser);
		}
		let mut tx = self.ports.uow.begin().await?;
		tx.lock_decision(key).await?;
		// Read again after the lock: a client revoked before it is seen here,
		// and the notice of one revoked later waits for this decision.
		let client = self.active_client(key).await?;
		let now = self.ports.clock.now();
		if !now.is_before(checked.request.expires_at) {
			return Err(ScreenRefusal::UnusableRequest);
		}
		if let Some(record) = tx.records().find(&id.hash()).await? {
			return self.decided(&checked, &record);
		}
		let checked = Checked { client, ..checked };
		let asked = checked.asked();
		let Checked { id, key, .. } = &checked;
		let outcome = match decision {
			UserDecision::Reject => {
				let event = AuditEvent::rejected(key, asked, &call.context, now);
				record(tx.as_mut(), &event).await?;
				ConsentOutcome::Rejected
			}
			UserDecision::Accept => {
				// FR-024: a first party client keeps no grant.
				if !checked.client.first_party {
					let mut grant = match tx.grants().find_for_update(key).await? {
						Some(mut grant) => {
							grant.extend(&asked, now);
							tx.grants().save(&grant).await?;
							grant
						}
						None => {
							let grant = Grant::open(key.clone(), asked.clone(), now)
								.map_err(|_| ScreenRefusal::UnusableRequest)?;
							tx.grants().insert(&grant).await?;
							grant
						}
					};
					let user = Actor::User(key.sub.clone());
					record_changes(tx.as_mut(), &mut grant, &user, &call.context).await?;
				}
				ConsentOutcome::Accepted(asked)
			}
		};
		tx.records()
			.insert(&ConsentRecord::new(
				id.hash(),
				key.sub.clone(),
				outcome,
				checked.request.expires_at,
			))
			.await?;
		tx.commit().await?;
		Ok(self.back(id))
	}

	/// FR-023. A decision of another user is not theirs to go on with.
	fn decided(
		&self,
		checked: &Checked,
		record: &ConsentRecord,
	) -> Result<ScreenOutcome, ScreenRefusal> {
		if record.sub() == &checked.key.sub {
			Ok(self.back(&checked.id))
		} else {
			Err(ScreenRefusal::OtherUser)
		}
	}

	fn back(&self, id: &RequestId) -> ScreenOutcome {
		ScreenOutcome::Return(self.ports.pending.return_location(id))
	}

	/// In order: the request, the browser and the client.
	async fn check(&self, call: &ScreenCall) -> Result<Checked, ScreenRefusal> {
		let id = RequestId::parse(&call.id).ok_or(ScreenRefusal::UnusableRequest)?;
		let request = self
			.ports
			.pending
			.find(&id)
			.await?
			.ok_or(ScreenRefusal::UnusableRequest)?;
		let sub = request.sub.clone().ok_or(ScreenRefusal::UnusableRequest)?;
		let now = self.ports.clock.now();
		if !self
			.ports
			.sessions
			.has_session_of(&sub, &call.cookies, now)
			.await?
		{
			return Err(ScreenRefusal::NoSessionOfTheUser);
		}
		let key = GrantKey::new(sub, request.client_id.clone());
		let client = self.active_client(&key).await?;
		Ok(Checked {
			id,
			key,
			request,
			client,
		})
	}

	async fn active_client(&self, key: &GrantKey) -> Result<Client, ScreenRefusal> {
		self.ports
			.clients
			.find(&key.client_id)
			.await?
			.filter(|client| client.active)
			.ok_or(ScreenRefusal::ClientNotActive)
	}
}
