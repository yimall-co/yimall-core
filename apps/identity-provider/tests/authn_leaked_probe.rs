//! Public contract of the leaked-password API adapter (FR-063, FR-065, BR-010,
//! BR-028; decision 6). The detailed behavior against a local server (prefix
//! only, redirects, timeouts, size cap) is covered by the adapter's unit
//! tests; here the strict public constructor: https only, nothing local is
//! ever contacted. No real network access.

use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use identity_provider::authentication::application::ports::LeakedPasswordProbe;
use identity_provider::authentication::domain::SecretText;
use identity_provider::authentication::infrastructure::{
	HibpLeakedPasswordProbe, InvalidProbeUrl, PROBE_TIMEOUT,
};

#[test]
fn the_timeout_is_two_seconds() {
	assert_eq!(PROBE_TIMEOUT, Duration::from_secs(2));
}

#[test]
fn only_https_urls_without_credentials_query_or_fragment_are_accepted() {
	assert!(HibpLeakedPasswordProbe::new("https://api.pwnedpasswords.com/range/").is_ok());
	assert_eq!(
		HibpLeakedPasswordProbe::new("http://api.pwnedpasswords.com/range/").err(),
		Some(InvalidProbeUrl::NotHttps)
	);
	assert_eq!(
		HibpLeakedPasswordProbe::new("ftp://example.com/range/").err(),
		Some(InvalidProbeUrl::NotHttps)
	);
	assert_eq!(
		HibpLeakedPasswordProbe::new("not a url").err(),
		Some(InvalidProbeUrl::Malformed)
	);
	for url in [
		"https://user:pw@example.com/range/",
		"https://example.com/range/?k=1",
		"https://example.com/range/#x",
	] {
		assert_eq!(
			HibpLeakedPasswordProbe::new(url).err(),
			Some(InvalidProbeUrl::Unexpected),
			"{url}"
		);
	}
}

// BR-028: a destination that is not public is never contacted, so the probe
// answers "unavailable" and identity's local list decides
#[tokio::test(flavor = "multi_thread")]
async fn a_local_destination_is_never_contacted() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	listener.set_nonblocking(true).unwrap();
	let accepted = Arc::new(AtomicUsize::new(0));
	let counter = Arc::clone(&accepted);
	let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
	let flag = Arc::clone(&stop);
	let server = std::thread::spawn(move || {
		while !flag.load(Ordering::SeqCst) {
			if listener.accept().is_ok() {
				counter.fetch_add(1, Ordering::SeqCst);
			}
			std::thread::sleep(Duration::from_millis(10));
		}
	});
	for host in ["127.0.0.1", "localhost", "[::1]"] {
		let probe = HibpLeakedPasswordProbe::new(&format!("https://{host}:{port}/range/")).unwrap();
		let answer = probe.is_leaked(&SecretText::new("Camion#2027")).await;
		assert!(answer.is_err(), "{host}: {answer:?}");
	}
	stop.store(true, Ordering::SeqCst);
	server.join().unwrap();
	assert_eq!(accepted.load(Ordering::SeqCst), 0, "no connection was made");
}
