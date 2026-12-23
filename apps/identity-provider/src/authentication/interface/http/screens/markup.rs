//! HTML fragments whose escaping cannot be skipped. A template is a
//! `&'static str` written in the source, so no received value can be one; every
//! value that fills it is either a [`Html`] fragment already built this way or
//! text, which is escaped here.

/// A fragment of safe HTML.
#[derive(Clone, Default)]
pub(super) struct Html(String);

impl Html {
	/// Replaces each `{}` of `template`, in order, by its part.
	pub fn fill(template: &'static str, parts: &[&dyn Part]) -> Self {
		let mut pieces = template.split("{}");
		let mut out = String::from(pieces.next().unwrap_or_default());
		let mut used = 0;
		for piece in pieces {
			if let Some(part) = parts.get(used) {
				part.write(&mut out);
			}
			used += 1;
			out.push_str(piece);
		}
		debug_assert_eq!(used, parts.len(), "placeholders of {template:?}");
		Self(out)
	}

	/// A literal fragment.
	pub fn of(literal: &'static str) -> Self {
		Self(literal.to_owned())
	}

	pub fn join(fragments: impl IntoIterator<Item = Html>) -> Self {
		Self(fragments.into_iter().map(|fragment| fragment.0).collect())
	}

	pub fn into_string(self) -> String {
		self.0
	}
}

/// A value that can fill a template.
pub(super) trait Part {
	fn write(&self, out: &mut String);
}

impl Part for Html {
	fn write(&self, out: &mut String) {
		out.push_str(&self.0);
	}
}

/// Text: escaped for element content and for quoted attribute values.
impl Part for &str {
	fn write(&self, out: &mut String) {
		for c in self.chars() {
			match c {
				'&' => out.push_str("&amp;"),
				'<' => out.push_str("&lt;"),
				'>' => out.push_str("&gt;"),
				'"' => out.push_str("&quot;"),
				'\'' => out.push_str("&#39;"),
				other => out.push(other),
			}
		}
	}
}

impl Part for String {
	fn write(&self, out: &mut String) {
		self.as_str().write(out);
	}
}

impl Part for u64 {
	fn write(&self, out: &mut String) {
		out.push_str(&self.to_string());
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn text_is_escaped_and_fragments_are_not() {
		let inner = Html::fill("<b>{}</b>", &[&"a&b"]);
		let outer = Html::fill(
			"<p title=\"{}\">{}{}</p>",
			&[&"\"><script>'x'</script>", &inner, &7_u64],
		);
		assert_eq!(
			outer.into_string(),
			"<p title=\"&quot;&gt;&lt;script&gt;&#39;x&#39;&lt;/script&gt;\"><b>a&amp;b</b>7</p>"
		);
	}

	#[test]
	fn a_placeholder_inside_a_value_is_not_expanded() {
		let filled = Html::fill("{}|{}", &[&"{}", &"z"]);
		assert_eq!(filled.into_string(), "{}|z");
	}
}
