//! Adapter of the leaked-password API (FR-063 to FR-065, BR-010, BR-028): the
//! k-anonymity range query of the *Have I Been Pwned* service over `ureq`.
//!
//! What goes out is **only** the first 5 hexadecimal characters of the SHA-1
//! of the password, in the path of a `GET`. Neither the password nor the rest
//! of the hash ever leaves the process (FR-064); the answer is the list of the
//! suffixes of that range and the comparison is local.
//!
//! The API base URL is configuration of the deployment (the SPEC names no URL):
//! it is a required parameter of the constructor, and the wiring of T-07
//! reads it from the environment.
//!
//! Hardening (the destination is configured, but the adapter does not trust the
//! network any more than it must), in the style of the push sender of
//! `audit-and-security`, re-implemented here because contexts do not share
//! infrastructure:
//!
//! - only `https`, no redirects, no proxy, and **2 seconds** for the whole
//!   exchange (FR-065, BR-028);
//! - a resolver of its own checks **the addresses it will connect to**: if any
//!   is loopback, private, link-local, multicast, unspecified, shared (CGNAT),
//!   reserved or of documentation, it does not connect. Check and connection
//!   use the same resolution, so DNS rebinding cannot dodge it;
//! - the response is read with a size cap and any answer that is not a clean
//!   `200` with well-formed lines is "no answer";
//! - nothing of the password, the hash or the response reaches `Debug`.
//!
//! Any failure is [`ProbeUnavailable`]: the caller then relies on the local list
//! (FR-065).

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use async_trait::async_trait;
use sha1::{Digest, Sha1};
use thiserror::Error;
use ureq::Agent;
use ureq::config::Config;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use url::Url;

use crate::authentication::application::ports::{LeakedPasswordProbe, ProbeUnavailable};
use crate::authentication::domain::SecretText;

/// The API is waited for 2 seconds at most (FR-065, BR-028).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
/// Largest response read. A range has a few hundred lines of ~45 bytes; even
/// with padding it stays far below this.
const MAX_RESPONSE_BYTES: u64 = 512 * 1024;
/// Hexadecimal characters of the hash that go to the API (FR-064).
const PREFIX_CHARS: usize = 5;
/// Characters of the rest of a SHA-1 (40 - 5).
const SUFFIX_CHARS: usize = 35;

/// The configured base URL cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum InvalidProbeUrl {
	#[error("the leaked-password API URL is not a valid URL")]
	Malformed,
	#[error("the leaked-password API URL must use https")]
	NotHttps,
	#[error("the leaked-password API URL must not carry credentials, a query or a fragment")]
	Unexpected,
}

/// ¿Is it an address the adapter may connect to? Only the public routable ones.
pub fn is_public_address(address: IpAddr) -> bool {
	match address {
		IpAddr::V4(v4) => is_public_v4(v4),
		IpAddr::V6(v6) => is_public_v6(v6),
	}
}

fn is_public_v4(address: Ipv4Addr) -> bool {
	let [a, b, c, _] = address.octets();
	!(address.is_unspecified()
		|| address.is_loopback()
		|| address.is_private()
		|| address.is_link_local()
		|| address.is_broadcast()
		|| address.is_multicast()
		|| address.is_documentation()
		// 0.0.0.0/8 ("this network")
		|| a == 0
		// 100.64.0.0/10 (shared space, CGNAT)
		|| (a == 100 && (b & 0b1100_0000) == 64)
		// 192.0.0.0/24 (IETF protocol)
		|| (a == 192 && b == 0 && c == 0)
		// 198.18.0.0/15 (benchmarking)
		|| (a == 198 && (b & 0b1111_1110) == 18)
		// 240.0.0.0/4 (reserved)
		|| a >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
	// ::ffff:a.b.c.d is judged as the IPv4 it carries.
	if let Some(v4) = address.to_ipv4_mapped() {
		return is_public_v4(v4);
	}
	let segments = address.segments();
	// 2002::/16 (6to4) carries an IPv4 in bytes 2 to 5.
	if segments[0] == 0x2002 {
		let v4 = Ipv4Addr::new(
			(segments[1] >> 8) as u8,
			segments[1] as u8,
			(segments[2] >> 8) as u8,
			segments[2] as u8,
		);
		return is_public_v4(v4);
	}
	!(address.is_unspecified()
		|| address.is_loopback()
		|| address.is_multicast()
		// fc00::/7 (unique local)
		|| (segments[0] & 0xfe00) == 0xfc00
		// fe80::/10 (link local)
		|| (segments[0] & 0xffc0) == 0xfe80
		// 2001:db8::/32 (documentation)
		|| (segments[0] == 0x2001 && segments[1] == 0x0db8)
		// 64:ff9b::/96 (NAT64: reaches internal IPv4)
		|| (segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2..6] == [0, 0, 0, 0]))
}

/// Resolver that only admits destinations whose resolved addresses are all
/// public (see the module documentation on DNS rebinding).
#[derive(Debug)]
struct PublicOnlyResolver {
	inner: DefaultResolver,
	/// Only the tests with local servers turn it on.
	allow_non_public: bool,
}

impl Resolver for PublicOnlyResolver {
	fn resolve(
		&self,
		uri: &ureq::http::Uri,
		config: &Config,
		timeout: NextTimeout,
	) -> Result<ResolvedSocketAddrs, ureq::Error> {
		let resolved = self.inner.resolve(uri, config, timeout)?;
		if self.allow_non_public || resolved.iter().all(|addr| is_public_address(addr.ip())) {
			Ok(resolved)
		} else {
			Err(ureq::Error::Io(io::Error::new(
				io::ErrorKind::PermissionDenied,
				"destination is not public",
			)))
		}
	}
}

/// The first 5 hexadecimal characters of the SHA-1 (the only thing that goes
/// out) and the other 35 (which stay here), in uppercase.
fn split_sha1(password: &SecretText) -> (String, String) {
	let hex: String = Sha1::digest(password.expose().as_bytes())
		.iter()
		.map(|byte| format!("{byte:02X}"))
		.collect();
	let (prefix, suffix) = hex.split_at(PREFIX_CHARS);
	(prefix.to_owned(), suffix.to_owned())
}

/// Is `suffix` in the body of a range response? `None` if the body is not what
/// the API answers: a line is `SUFFIX:COUNT` with 35 hexadecimal characters and
/// a decimal count. A count of 0 is padding and does not count as a hit.
fn range_contains(body: &str, suffix: &str) -> Option<bool> {
	let mut found = false;
	for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
		let (candidate, count) = line.split_once(':')?;
		let count: u64 = count.trim().parse().ok()?;
		if candidate.len() != SUFFIX_CHARS || !candidate.bytes().all(|b| b.is_ascii_hexdigit()) {
			return None;
		}
		if count > 0 && candidate.eq_ignore_ascii_case(suffix) {
			found = true;
		}
	}
	Some(found)
}

/// [`LeakedPasswordProbe`] over `ureq` (blocking, in `spawn_blocking`).
#[derive(Debug, Clone)]
pub struct HibpLeakedPasswordProbe {
	agent: Agent,
	/// Base URL ending in `/`; the prefix is appended.
	base: String,
}

impl HibpLeakedPasswordProbe {
	/// `base_url` is the range endpoint, for instance
	/// `https://api.pwnedpasswords.com/range/` (the SPEC names none).
	pub fn new(base_url: &str) -> Result<Self, InvalidProbeUrl> {
		Self::build(base_url, PROBE_TIMEOUT, true)
	}

	fn build(base_url: &str, timeout: Duration, strict: bool) -> Result<Self, InvalidProbeUrl> {
		let parsed = Url::parse(base_url).map_err(|_| InvalidProbeUrl::Malformed)?;
		if parsed.host_str().is_none() {
			return Err(InvalidProbeUrl::Malformed);
		}
		if strict && parsed.scheme() != "https" {
			return Err(InvalidProbeUrl::NotHttps);
		}
		if !strict && !matches!(parsed.scheme(), "https" | "http") {
			return Err(InvalidProbeUrl::NotHttps);
		}
		if !parsed.username().is_empty()
			|| parsed.password().is_some()
			|| parsed.query().is_some()
			|| parsed.fragment().is_some()
		{
			return Err(InvalidProbeUrl::Unexpected);
		}
		let mut base = parsed.to_string();
		if !base.ends_with('/') {
			base.push('/');
		}
		let config = Config::builder()
			.max_redirects(0)
			.http_status_as_error(false)
			.https_only(strict)
			.proxy(None)
			.timeout_global(Some(timeout))
			.build();
		let resolver = PublicOnlyResolver {
			inner: DefaultResolver::default(),
			allow_non_public: !strict,
		};
		Ok(Self {
			agent: Agent::with_parts(config, DefaultConnector::default(), resolver),
			base,
		})
	}

	/// Only tests: admits `http` and local destinations, with its own timeout.
	#[cfg(test)]
	fn permissive(base_url: &str, timeout: Duration) -> Self {
		Self::build(base_url, timeout, false).expect("a valid test URL")
	}

	async fn query(&self, password: &SecretText) -> Result<bool, ProbeUnavailable> {
		let (prefix, suffix) = split_sha1(password);
		let agent = self.agent.clone();
		let url = format!("{}{prefix}", self.base);
		tokio::task::spawn_blocking(move || -> Result<bool, ProbeUnavailable> {
			let mut response = agent
				.get(&url)
				.header("Accept", "text/plain")
				.call()
				.map_err(|_| ProbeUnavailable)?;
			if response.status().as_u16() != 200 {
				return Err(ProbeUnavailable);
			}
			let body = response
				.body_mut()
				.with_config()
				.limit(MAX_RESPONSE_BYTES)
				.read_to_string()
				.map_err(|_| ProbeUnavailable)?;
			range_contains(&body, &suffix).ok_or(ProbeUnavailable)
		})
		.await
		.map_err(|_| ProbeUnavailable)?
	}
}

#[async_trait]
impl LeakedPasswordProbe for HibpLeakedPasswordProbe {
	async fn is_leaked(&self, password: &SecretText) -> Result<bool, ProbeUnavailable> {
		self.query(password).await
	}
}

#[cfg(test)]
mod tests {
	use std::io::{Read, Write};
	use std::net::TcpListener;
	use std::sync::atomic::{AtomicUsize, Ordering};
	use std::sync::{Arc, Mutex};
	use std::thread;

	use super::*;

	const PASSWORD: &str = "Camion#2026";

	fn ip(raw: &str) -> IpAddr {
		raw.parse().unwrap()
	}

	fn secret() -> SecretText {
		SecretText::new(PASSWORD)
	}

	/// SHA-1 of the test password, uppercase.
	fn full_hash() -> String {
		let (prefix, suffix) = split_sha1(&secret());
		format!("{prefix}{suffix}")
	}

	// FR-064: the split is exactly 5 + 35 characters of the SHA-1
	#[test]
	fn the_hash_is_split_in_a_5_character_prefix_and_the_rest() {
		// SHA-1("password") = 5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8
		let (prefix, suffix) = split_sha1(&SecretText::new("password"));
		assert_eq!(prefix, "5BAA6");
		assert_eq!(suffix, "1E4C9B93F3F0682250B6CF8331B7EE68FD8");
	}

	#[test]
	fn non_public_addresses_are_rejected() {
		for blocked in [
			"127.0.0.1",
			"10.0.0.1",
			"172.16.0.1",
			"192.168.1.1",
			"169.254.169.254",
			"0.0.0.0",
			"100.64.0.1",
			"192.0.0.1",
			"198.18.0.1",
			"192.0.2.1",
			"224.0.0.1",
			"255.255.255.255",
			"240.0.0.1",
			"::1",
			"::",
			"fc00::1",
			"fe80::1",
			"ff02::1",
			"2001:db8::1",
			"::ffff:127.0.0.1",
			"::ffff:169.254.169.254",
			"2002:7f00:1::1",
			"64:ff9b::7f00:1",
		] {
			assert!(!is_public_address(ip(blocked)), "{blocked}");
		}
	}

	#[test]
	fn public_addresses_pass() {
		for public in [
			"8.8.8.8",
			"1.1.1.1",
			"172.15.255.255",
			"100.63.255.255",
			"2606:4700:4700::1111",
			"::ffff:8.8.8.8",
		] {
			assert!(is_public_address(ip(public)), "{public}");
		}
	}

	#[test]
	fn the_url_must_be_https_without_credentials_query_or_fragment() {
		for url in [
			"https://api.pwnedpasswords.com/range/",
			"https://api.pwnedpasswords.com/range",
			"https://api.pwnedpasswords.com:8443/range/",
		] {
			assert!(HibpLeakedPasswordProbe::new(url).is_ok(), "{url}");
		}
		assert_eq!(
			HibpLeakedPasswordProbe::new("http://api.pwnedpasswords.com/range/").unwrap_err(),
			InvalidProbeUrl::NotHttps
		);
		assert_eq!(
			HibpLeakedPasswordProbe::new("ftp://x/range/").unwrap_err(),
			InvalidProbeUrl::NotHttps
		);
		assert_eq!(
			HibpLeakedPasswordProbe::new("not a url").unwrap_err(),
			InvalidProbeUrl::Malformed
		);
		for url in [
			"https://user:pass@api.pwnedpasswords.com/range/",
			"https://api.pwnedpasswords.com/range/?x=1",
			"https://api.pwnedpasswords.com/range/#top",
		] {
			assert_eq!(
				HibpLeakedPasswordProbe::new(url).unwrap_err(),
				InvalidProbeUrl::Unexpected,
				"{url}"
			);
		}
	}

	#[test]
	fn range_bodies_are_read_strictly() {
		let suffix = "1E4C9B93F3F0682250B6CF8331B7EE68FD8";
		let other = "0000000000000000000000000000000000A";
		assert_eq!(
			range_contains(&format!("{other}:3\r\n{suffix}:10\r\n"), suffix),
			Some(true)
		);
		// case-insensitive
		assert_eq!(
			range_contains(&format!("{}:1", suffix.to_lowercase()), suffix),
			Some(true)
		);
		assert_eq!(range_contains(&format!("{other}:3"), suffix), Some(false));
		// padding (count 0) is not a hit
		assert_eq!(range_contains(&format!("{suffix}:0"), suffix), Some(false));
		assert_eq!(range_contains("", suffix), Some(false));
		for malformed in [
			"<html>nope</html>",
			"abc:1",
			&format!("{suffix}:x"),
			suffix,
			&format!("{}Z:1", &suffix[1..]),
		] {
			assert_eq!(range_contains(malformed, suffix), None, "{malformed}");
		}
	}

	/// A local server that answers every connection with what `respond` says
	/// for the request path, after an optional delay, and records what it saw.
	struct TestServer {
		url: String,
		requests: Arc<Mutex<Vec<String>>>,
		accepted: Arc<AtomicUsize>,
	}

	impl TestServer {
		fn start(respond: impl Fn(&str) -> (String, Duration) + Send + Sync + 'static) -> Self {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/range/", listener.local_addr().unwrap());
			let requests = Arc::new(Mutex::new(Vec::new()));
			let accepted = Arc::new(AtomicUsize::new(0));
			let (log, count) = (Arc::clone(&requests), Arc::clone(&accepted));
			let respond = Arc::new(respond);
			thread::spawn(move || {
				for stream in listener.incoming() {
					let Ok(mut stream) = stream else { return };
					count.fetch_add(1, Ordering::SeqCst);
					let (log, respond) = (Arc::clone(&log), Arc::clone(&respond));
					thread::spawn(move || {
						let mut received = Vec::new();
						let mut chunk = [0_u8; 1024];
						loop {
							let n = stream.read(&mut chunk).unwrap_or(0);
							if n == 0 {
								return;
							}
							received.extend_from_slice(&chunk[..n]);
							if received.windows(4).any(|w| w == b"\r\n\r\n") {
								break;
							}
						}
						let raw = String::from_utf8_lossy(&received).into_owned();
						let path = raw
							.lines()
							.next()
							.and_then(|line| line.split_whitespace().nth(1))
							.unwrap_or("")
							.to_owned();
						log.lock().unwrap().push(raw);
						let (response, delay) = respond(&path);
						thread::sleep(delay);
						let _ = stream.write_all(response.as_bytes());
					});
				}
			});
			Self {
				url,
				requests,
				accepted,
			}
		}

		fn requests(&self) -> Vec<String> {
			self.requests.lock().unwrap().clone()
		}
	}

	fn ok(body: &str) -> (String, Duration) {
		(
			format!(
				"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
				body.len()
			),
			Duration::ZERO,
		)
	}

	fn status(code: u16) -> (String, Duration) {
		(
			format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
			Duration::ZERO,
		)
	}

	fn probe(server: &TestServer) -> HibpLeakedPasswordProbe {
		HibpLeakedPasswordProbe::permissive(&server.url, Duration::from_secs(5))
	}

	// FR-063: a password whose hash is in the range is leaked
	#[tokio::test]
	async fn a_hash_in_the_range_is_a_leaked_password() {
		let (_, suffix) = split_sha1(&secret());
		let server = TestServer::start(move |_| ok(&format!("{suffix}:42\r\n")));
		assert_eq!(probe(&server).is_leaked(&secret()).await, Ok(true));
	}

	#[tokio::test]
	async fn a_hash_outside_the_range_is_not_leaked() {
		let server = TestServer::start(|_| ok("0000000000000000000000000000000000A:7\r\n"));
		assert_eq!(probe(&server).is_leaked(&secret()).await, Ok(false));
	}

	// FR-064: only the 5-character prefix goes out; nothing else identifies the
	// password
	#[tokio::test]
	async fn only_the_five_character_prefix_is_sent() {
		let server = TestServer::start(|_| ok(""));
		probe(&server).is_leaked(&secret()).await.unwrap();
		let requests = server.requests();
		assert_eq!(requests.len(), 1);
		let raw = &requests[0];
		let hash = full_hash();
		let first_line = raw.lines().next().unwrap();
		assert_eq!(first_line, format!("GET /range/{} HTTP/1.1", &hash[..5]));
		assert!(!raw.contains(PASSWORD), "the password was sent");
		assert!(!raw.contains(&hash[..6]), "more than the prefix was sent");
		assert!(!raw.contains(&hash[5..]), "the suffix was sent");
		assert!(
			!raw.to_ascii_uppercase().contains(&hash[5..15]),
			"part of the suffix was sent"
		);
	}

	// FR-065, BR-028: no answer in the time limit
	#[tokio::test]
	async fn a_slow_api_is_no_answer() {
		let server = TestServer::start(|_| {
			let (response, _) = ok("");
			(response, Duration::from_millis(1_500))
		});
		let slow = HibpLeakedPasswordProbe::permissive(&server.url, Duration::from_millis(250));
		let started = std::time::Instant::now();
		assert_eq!(slow.is_leaked(&secret()).await, Err(ProbeUnavailable));
		assert!(started.elapsed() < Duration::from_millis(1_200));
	}

	#[tokio::test]
	async fn the_default_limit_is_two_seconds() {
		assert_eq!(PROBE_TIMEOUT, Duration::from_secs(2));
	}

	#[tokio::test]
	async fn anything_but_a_clean_200_is_no_answer() {
		for code in [201, 204, 400, 403, 404, 429, 500, 503] {
			let server = TestServer::start(move |_| status(code));
			assert_eq!(
				probe(&server).is_leaked(&secret()).await,
				Err(ProbeUnavailable),
				"{code}"
			);
		}
		let garbage = TestServer::start(|_| ok("<html>captive portal</html>"));
		assert_eq!(
			probe(&garbage).is_leaked(&secret()).await,
			Err(ProbeUnavailable)
		);
	}

	// A redirect (to an internal address, say) is never followed
	#[tokio::test]
	async fn a_redirect_is_not_followed() {
		let target = TestServer::start(|_| ok("0000000000000000000000000000000000A:7\r\n"));
		let location = format!("{}x", target.url);
		let redirecting = TestServer::start(move |_| {
			(
				format!(
					"HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
				),
				Duration::ZERO,
			)
		});
		assert_eq!(
			probe(&redirecting).is_leaked(&secret()).await,
			Err(ProbeUnavailable)
		);
		assert_eq!(target.accepted.load(Ordering::SeqCst), 0);
	}

	#[tokio::test]
	async fn an_oversized_response_is_no_answer() {
		let big = format!(
			"{}\r\n",
			"0000000000000000000000000000000000A:1\r\n".repeat(20_000)
		);
		assert!(big.len() as u64 > MAX_RESPONSE_BYTES);
		let server = TestServer::start(move |_| ok(&big));
		assert_eq!(
			probe(&server).is_leaked(&secret()).await,
			Err(ProbeUnavailable)
		);
	}

	// The strict adapter never reaches a local destination
	#[tokio::test]
	async fn a_non_public_destination_is_never_contacted() {
		let server = TestServer::start(|_| ok(""));
		let tls_url = server.url.replacen("http://", "https://", 1);
		let strict = HibpLeakedPasswordProbe::new(&tls_url).unwrap();
		assert_eq!(strict.is_leaked(&secret()).await, Err(ProbeUnavailable));
		assert_eq!(server.accepted.load(Ordering::SeqCst), 0);
	}

	#[test]
	fn debug_shows_neither_the_password_nor_the_hash() {
		let probe = HibpLeakedPasswordProbe::new("https://api.pwnedpasswords.com/range/").unwrap();
		let shown = format!("{probe:?} {:?}", secret());
		assert!(!shown.contains(PASSWORD));
		assert!(!shown.contains(&full_hash()));
	}
}
