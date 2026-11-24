use super::*;

const TOKEN: &str = "token-de-administracion-0123456789";

fn authenticator() -> StaticTokenAdminAuthenticator {
	StaticTokenAdminAuthenticator::new(Some(TOKEN))
}

fn assert_unauthenticated(result: Result<(), DomainError>) {
	assert!(
		matches!(result, Err(DomainError::Unauthenticated { .. })),
		"{result:?}"
	);
}

// D-19: sin token configurado se deniega todo, también una credencial plausible
#[test]
fn d19_without_a_configured_token_everything_is_denied() {
	for configured in [None, Some("")] {
		let acl = StaticTokenAdminAuthenticator::new(configured);
		for header in [
			None,
			Some(""),
			Some("Bearer"),
			Some("Bearer "),
			Some(&*format!("Bearer {TOKEN}")),
			Some("Bearer cualquiera"),
		] {
			assert_unauthenticated(acl.authenticate(header));
		}
	}
}

// FR-070: el token configurado autentica (esquema insensible a mayúsculas)
#[test]
fn fr070_the_configured_token_authenticates() {
	let acl = authenticator();
	for scheme in ["Bearer", "bearer", "BEARER"] {
		assert!(
			acl.authenticate(Some(&format!("{scheme} {TOKEN}"))).is_ok(),
			"{scheme}"
		);
	}
}

// FR-070: cualquier otra cosa es `Unauthenticated`
#[test]
fn fr070_anything_else_is_unauthenticated() {
	let acl = authenticator();
	assert_unauthenticated(acl.authenticate(None));
	assert_unauthenticated(acl.authenticate(Some("")));
	assert_unauthenticated(acl.authenticate(Some("Bearer")));
	assert_unauthenticated(acl.authenticate(Some("Bearer ")));
	assert_unauthenticated(acl.authenticate(Some("Bearer otro-token")));
	assert_unauthenticated(acl.authenticate(Some(&format!("Basic {TOKEN}"))));
	assert_unauthenticated(acl.authenticate(Some(TOKEN)));
	assert_unauthenticated(acl.authenticate(Some(&format!("Bearer {TOKEN}x"))));
	assert_unauthenticated(acl.authenticate(Some(&format!("Bearer {}", &TOKEN[1..]))));
	assert_unauthenticated(acl.authenticate(Some(&format!("Bearer {TOKEN} extra"))));
}

// NFR-003: el `Debug` no revela el token configurado
#[test]
fn nfr003_debug_does_not_reveal_the_token() {
	let rendered = format!("{:?}", authenticator());
	assert!(!rendered.contains(TOKEN), "{rendered}");
	assert!(!rendered.contains("token-de"), "{rendered}");
}
