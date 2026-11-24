//! Tipo de un evento de auditoría.

/// Hechos auditables del registro (FR-087, FR-088).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditEventType {
	ClientRegistered,
	ClientMetadataUpdated,
	/// El propio cliente eliminó su registro (RFC 7592).
	ClientDeleted,
	ClientSuspended,
	ClientReactivated,
	/// El administrador revocó al cliente.
	ClientRevoked,
	ClientPromoted,
	ClientDemoted,
	ClientSecretRotated,
	InitialAccessTokenIssued,
	InitialAccessTokenUsed,
	InitialAccessTokenRevoked,
}

impl AuditEventType {
	/// Todos los tipos, en el orden del SPEC (FR-087 y luego FR-088).
	pub const ALL: [Self; 12] = [
		Self::ClientRegistered,
		Self::ClientMetadataUpdated,
		Self::ClientDeleted,
		Self::ClientSuspended,
		Self::ClientReactivated,
		Self::ClientRevoked,
		Self::ClientPromoted,
		Self::ClientDemoted,
		Self::ClientSecretRotated,
		Self::InitialAccessTokenIssued,
		Self::InitialAccessTokenUsed,
		Self::InitialAccessTokenRevoked,
	];

	/// Nombre estable, para persistencia y consultas.
	pub fn as_str(&self) -> &'static str {
		match self {
			Self::ClientRegistered => "client_registered",
			Self::ClientMetadataUpdated => "client_metadata_updated",
			Self::ClientDeleted => "client_deleted",
			Self::ClientSuspended => "client_suspended",
			Self::ClientReactivated => "client_reactivated",
			Self::ClientRevoked => "client_revoked",
			Self::ClientPromoted => "client_promoted",
			Self::ClientDemoted => "client_demoted",
			Self::ClientSecretRotated => "client_secret_rotated",
			Self::InitialAccessTokenIssued => "initial_access_token_issued",
			Self::InitialAccessTokenUsed => "initial_access_token_used",
			Self::InitialAccessTokenRevoked => "initial_access_token_revoked",
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	// FR-087 / FR-088: un tipo estable por cada hecho auditable
	#[test]
	fn each_type_has_a_distinct_stable_name() {
		let names: Vec<&str> = AuditEventType::ALL
			.iter()
			.map(AuditEventType::as_str)
			.collect();
		assert_eq!(
			names,
			[
				"client_registered",
				"client_metadata_updated",
				"client_deleted",
				"client_suspended",
				"client_reactivated",
				"client_revoked",
				"client_promoted",
				"client_demoted",
				"client_secret_rotated",
				"initial_access_token_issued",
				"initial_access_token_used",
				"initial_access_token_revoked",
			]
		);
	}

	#[test]
	fn all_lists_every_type_once() {
		for (index, event_type) in AuditEventType::ALL.iter().enumerate() {
			assert!(!AuditEventType::ALL[index + 1..].contains(event_type));
		}
		assert_eq!(AuditEventType::ALL.len(), 12);
	}
}
