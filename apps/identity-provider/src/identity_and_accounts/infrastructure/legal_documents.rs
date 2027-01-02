//! Dónde se publican los términos y la política de datos (BR-015): los fija el
//! operador de despliegue.

use thiserror::Error;
use url::Url;

use crate::identity_and_accounts::application::LegalDocuments;

pub const TERMS_URL_VAR: &str = "IDP_TERMS_URL";
pub const DATA_POLICY_URL_VAR: &str = "IDP_DATA_POLICY_URL";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("la variable {0} no es una URL https válida")]
pub struct InvalidLegalUrl(&'static str);

/// Una variable ausente o vacía deja el documento sin enlace.
pub fn legal_documents_from_lookup(
	lookup: impl Fn(&str) -> Option<String>,
) -> Result<LegalDocuments, InvalidLegalUrl> {
	let read = |name: &'static str| {
		lookup(name)
			.filter(|value| !value.trim().is_empty())
			.map(|value| {
				Url::parse(value.trim())
					.ok()
					.filter(|url| url.scheme() == "https" && url.host_str().is_some())
					.map(String::from)
					.ok_or(InvalidLegalUrl(name))
			})
			.transpose()
	};
	Ok(LegalDocuments {
		terms_url: read(TERMS_URL_VAR)?,
		data_policy_url: read(DATA_POLICY_URL_VAR)?,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn each_url_is_optional_but_must_be_https() {
		let read = |url: &str| legal_documents_from_lookup(|_| Some(url.to_owned()));
		assert_eq!(
			legal_documents_from_lookup(|_| None).unwrap(),
			LegalDocuments::default()
		);
		assert_eq!(
			read("https://yimall.co/legal/terms")
				.unwrap()
				.terms_url
				.as_deref(),
			Some("https://yimall.co/legal/terms")
		);
		for bad in ["http://yimall.co/legal", "javascript:alert(1)", "terms"] {
			assert_eq!(read(bad), Err(InvalidLegalUrl(TERMS_URL_VAR)), "{bad}");
		}
	}
}
