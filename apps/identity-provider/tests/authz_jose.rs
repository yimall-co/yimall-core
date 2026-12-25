//! JOSE with keys of others, the `jwks_uri` cache, request objects and
//! `id_token_hint` (T-04).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use identity_provider::authorization::application::ports::*;
use identity_provider::authorization::application::{
	ClientCrypto, ClientCryptoError, IdTokenHintError, IdTokenHints, RequestObjectError,
	RequestObjects,
};
use identity_provider::authorization::domain::{ClientId, ScopeSet};
use identity_provider::authorization::infrastructure::memory::ManualClock;
use identity_provider::authorization::infrastructure::{
	CachingClientKeys, OsEntropy, RustCryptoClientJose, a128cbc_hs256_encrypt,
};
use identity_provider::client_registry::application::ports::JwksFetcher;
use identity_provider::client_registry::domain::{AbsoluteUrl, Jwks};
use identity_provider::key_management::application::ports::{JoseCrypto, KeyGenerator};
use identity_provider::key_management::domain::{Algorithm, ContentEncryption, PrivateKeyDer};
use identity_provider::key_management::infrastructure::crypto::{
	RustCryptoJose, RustCryptoKeyGenerator,
};
use identity_provider::shared_kernel::{DomainError, Timestamp};
use serde_json::{Value, json};

const T0: i64 = 1_800_000_000;
const ISSUER: &str = "https://idp.yimall.co";
const SUB: &str = "7d4f0c1e-3b52-4a0e-9a53-0c4b1f5f2a10";
const URI: &str = "https://client.example.com/jwks.json";

fn b64(bytes: impl AsRef<[u8]>) -> String {
	URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(raw: &str) -> Vec<u8> {
	URL_SAFE_NO_PAD.decode(raw).unwrap()
}

fn jose() -> Arc<RustCryptoClientJose> {
	Arc::new(RustCryptoClientJose::new(Arc::new(OsEntropy)))
}

fn set(keys: Vec<Value>) -> JwkSet {
	JwkSet(json!({ "keys": keys }))
}

struct Signer {
	alg: Algorithm,
	key: PrivateKeyDer,
	jwk: Value,
}

impl Signer {
	async fn new(alg: Algorithm, kid: &str) -> Self {
		let pair = RustCryptoKeyGenerator.generate(alg).await.unwrap();
		let mut jwk = pair.public_jwk.to_json();
		jwk["kid"] = kid.into();
		Self {
			alg,
			key: pair.private_key,
			jwk,
		}
	}

	fn sign(&self, header: Value, claims: &Value) -> String {
		let input = format!("{}.{}", b64(header.to_string()), b64(claims.to_string()));
		let signature = RustCryptoJose
			.sign(self.alg, &self.key, input.as_bytes())
			.unwrap();
		format!("{input}.{}", b64(signature))
	}

	fn jws(&self, claims: &Value) -> String {
		self.sign(
			json!({"alg": self.alg.as_str(), "kid": self.jwk["kid"]}),
			claims,
		)
	}
}

// ---- RFC vectors -------------------------------------------------------

const RS_N: &str = "ofgWCuLjybRlzo0tZWJjNiuSfb4p4fAkd_wWJcyQoTbji9k0l8W26mPddxHmfHQp-Vaw-4qPCJrcS2mJPMEzP1Pt0Bm4d4QlL-yRT-SFd2lZS-pCgNMsD1W_YpRPEwOWvG6b32690r2jZ47soMZo9wGzjb_7OMg0LOL-bSf63kpaSHSXndS5z5rexMdbBYUsLA9e-KXBdQOS-UTo7WTBEMa2R2CapHg665xsmtdVMTBQY4uDZlxvb3qCo5ZwKh9kG4LT6_I5IhlJH7aGhyxXFvUK-DWNmoudF8NAco9_h9iaGNj8q2ethFkMLs91kzk2PAcDTW9gb54h4FRWyuXpoQ";
const RFC_PAYLOAD: &str = "eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ";
const RS_SIG: &str = "cC4hiUPoj9Eetdgtv3hF80EGrhuB__dzERat0XF9g2VtQgr9PJbu3XOiZj5RZmh7AAuHIm4Bh-0Qc_lF5YKt_O8W2Fp5jujGbds9uJdbF9CUAr7t1dnZcAcQjbKBYNX4BAynRFdiuB--f_nZLgrnbyTyWzO75vRK5h6xBArLIARNPvkSjtQBMHlb1L07Qe7K0GarZRmB_eSN9383LcOLn6_dO--xi12jzDwusC-eOkHWEsqtFZESc6BfI7noOPqvhJ1phCnvWh6IeYI2w9QOYEUipUTI8np6LbgGY9Fs98rqVt5AXLIhWkWywlVmtVrBp0igcN_IoypGlUPQGe77Rw";
const ES_SIG: &str =
	"DtEhU3ljbEg8L38VWAfUAqOyKAM6-Xx-F4GawxaepmXFCgfTjDxw5djxLa8ISlSApmWQxfKTUJqPP3-Kg6NU1Q";

fn rs_key() -> Value {
	json!({"kty": "RSA", "n": RS_N, "e": "AQAB"})
}

fn es_key() -> Value {
	json!({"kty": "EC", "crv": "P-256",
		"x": "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU",
		"y": "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0"})
}

fn ed_key() -> Value {
	json!({"kty": "OKP", "crv": "Ed25519", "x": "11qYAYKxCrfVS_7TyWQHOg7hcvPapiMlrwIaaPcHURo"})
}

fn vectors() -> [(SigningAlg, String, Value); 3] {
	[
		// RFC 7515, appendix A.2.
		(
			SigningAlg::Rs256,
			format!("eyJhbGciOiJSUzI1NiJ9.{RFC_PAYLOAD}.{RS_SIG}"),
			rs_key(),
		),
		// RFC 7515, appendix A.3.
		(
			SigningAlg::Es256,
			format!("eyJhbGciOiJFUzI1NiJ9.{RFC_PAYLOAD}.{ES_SIG}"),
			es_key(),
		),
		// RFC 8037, appendix A.4.
		(
			SigningAlg::EdDsa,
			"eyJhbGciOiJFZERTQSJ9.RXhhbXBsZSBvZiBFZDI1NTE5IHNpZ25pbmc.hgyY0il_MGCjP0JzlnLWG1PPOt7-09PGcvMg3AIbQR6dWbhijcNR4ki4iylGjg5BhVsPt9g7sVvpAr_MuM0KAg".to_owned(),
			ed_key(),
		),
	]
}

fn tamper(jws: &str, part: usize) -> String {
	let mut parts: Vec<String> = jws.split('.').map(str::to_owned).collect();
	let mut bytes = unb64(&parts[part]);
	bytes[5] ^= 1;
	parts[part] = b64(bytes);
	parts.join(".")
}

#[test]
fn rfc_vectors_verify_and_a_tampered_one_does_not() {
	for (alg, jws, key) in vectors() {
		let keys = set(vec![rs_key(), es_key(), ed_key()]);
		let verified = jose().verify(&jws, &keys, &[alg]).unwrap();
		assert_eq!(verified.alg, alg);
		assert!(!verified.payload.is_empty());
		for bad in [tamper(&jws, 1), tamper(&jws, 2)] {
			assert_eq!(
				jose().verify(&bad, &set(vec![key.clone()]), &[alg]),
				Err(JoseError::Signature)
			);
		}
	}
}

#[test]
fn only_the_allowed_algorithms_verify() {
	let (_, jws, key) = vectors()[0].clone();
	for allowed in [&[SigningAlg::Es256][..], &[]] {
		assert_eq!(
			jose().verify(&jws, &set(vec![key.clone()]), allowed),
			Err(JoseError::Algorithm)
		);
	}
}

#[test]
fn none_hmac_and_key_type_confusion_are_rejected() {
	let keys = set(vec![rs_key(), es_key()]);
	for (header, expected) in [
		(json!({"alg": "none"}), JoseError::Algorithm),
		(json!({"alg": "None"}), JoseError::Algorithm),
		// The classic confusion: HMAC with the public key as the secret.
		(json!({"alg": "HS256"}), JoseError::Algorithm),
		(json!({"alg": "PS256"}), JoseError::Algorithm),
		(json!({}), JoseError::Malformed),
		(json!({"alg": 1}), JoseError::Malformed),
		(
			json!({"alg": "RS256", "crit": ["exp"]}),
			JoseError::Malformed,
		),
		(json!({"alg": "RS256", "b64": false}), JoseError::Malformed),
		(json!({"alg": "RS256", "zip": "DEF"}), JoseError::Malformed),
		(json!({"alg": "RS256", "kid": 7}), JoseError::Malformed),
	] {
		let jws = format!("{}.{RFC_PAYLOAD}.{RS_SIG}", b64(header.to_string()));
		assert_eq!(
			jose().verify(&jws, &keys, &SigningAlg::ALL),
			Err(expected),
			"{header}"
		);
	}
	// RS256 header with only an EC key, and the other way round.
	let (_, rs, _) = vectors()[0].clone();
	let (_, es, _) = vectors()[1].clone();
	for (jws, key) in [(rs, es_key()), (es, rs_key())] {
		assert_eq!(
			jose().verify(&jws, &set(vec![key]), &SigningAlg::ALL),
			Err(JoseError::UnknownKey)
		);
	}
}

#[test]
fn the_key_use_operations_alg_and_size_restrict_the_selection() {
	let (alg, jws, key) = vectors()[0].clone();
	for (member, value) in [
		("use", json!("enc")),
		("alg", json!("PS256")),
		("key_ops", json!(["encrypt"])),
		// 1024 bits: below the minimum of RFC 7518, 3.3.
		("n", json!(b64([0xc1_u8; 128]))),
		("n", json!(b64([0xc1_u8; 1024]))),
	] {
		let mut bad = key.clone();
		bad[member] = value;
		assert_eq!(
			jose().verify(&jws, &set(vec![bad]), &[alg]),
			Err(JoseError::UnknownKey),
			"{member}"
		);
	}
}

#[test]
fn malformed_and_oversized_tokens_are_rejected() {
	let keys = set(vec![rs_key()]);
	let oversized = format!(
		"eyJhbGciOiJSUzI1NiJ9.{}.{RS_SIG}",
		"A".repeat(MAX_JWS_BYTES)
	);
	let padded = format!("eyJhbGciOiJSUzI1NiJ9.{RFC_PAYLOAD}.{RS_SIG}==");
	for bad in [
		"",
		"abc.def",
		"a.b.c.d",
		"a.b.c.d.e",
		"!!!.e30.AA",
		"bm90IGpzb24.e30.AA",
		oversized.as_str(),
		padded.as_str(),
	] {
		assert_eq!(
			jose().verify(bad, &keys, &SigningAlg::ALL),
			Err(JoseError::Malformed),
			"{}",
			&bad[..bad.len().min(40)]
		);
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn the_kid_selects_the_key_and_embedded_keys_are_ignored() {
	let trusted = Signer::new(Algorithm::Es256, "k1").await;
	let other = Signer::new(Algorithm::Es256, "k2").await;
	let attacker = Signer::new(Algorithm::Es256, "k1").await;
	let keys = set(vec![other.jwk.clone(), trusted.jwk.clone()]);
	let claims = json!({"a": 1});
	let verify = |jws: &str| jose().verify(jws, &keys, &SigningAlg::ALL);

	assert!(verify(&trusted.jws(&claims)).is_ok());
	// Without kid, every compatible key is tried.
	assert!(verify(&trusted.sign(json!({"alg": "ES256"}), &claims)).is_ok());
	// An unknown kid is not verified with another key.
	assert_eq!(
		verify(&trusted.sign(json!({"alg": "ES256", "kid": "zz"}), &claims)),
		Err(JoseError::UnknownKey)
	);
	// A key or a URL in the header is never used.
	let injected = attacker.sign(
		json!({"alg": "ES256", "kid": "k1", "jwk": attacker.jwk,
			"jku": "https://evil.example.com/jwks", "x5u": "https://evil.example.com/c"}),
		&claims,
	);
	assert_eq!(verify(&injected), Err(JoseError::Signature));
}

#[test]
fn only_an_unsecured_jws_has_an_unsigned_payload() {
	let token = format!("{}.{}.", b64(r#"{"alg":"none"}"#), b64(r#"{"a":1}"#));
	assert_eq!(jose().unsigned(&token).unwrap(), br#"{"a":1}"#);
	for (bad, expected) in [
		(format!("{token}AA"), JoseError::Malformed),
		(vectors()[0].1.clone(), JoseError::Algorithm),
	] {
		assert_eq!(jose().unsigned(&bad), Err(expected));
	}
}

// ---- Encryption --------------------------------------------------------

// RFC 7518, appendix B.1.
#[test]
fn a128cbc_hs256_matches_the_rfc_vector() {
	let hex = |raw: &str| -> Vec<u8> {
		(0..raw.len())
			.step_by(2)
			.map(|i| u8::from_str_radix(&raw[i..i + 2], 16).unwrap())
			.collect()
	};
	let cek: Vec<u8> = (0..32).collect();
	let (ciphertext, tag) = a128cbc_hs256_encrypt(
		&cek,
		&hex("1af38c2dc2b96ffdd86694092341bc04"),
		b"The second principle of Auguste Kerckhoffs",
		b"A cipher system must not be required to be secret, and it must be able to fall into the hands of the enemy without inconvenience",
	)
	.unwrap();
	assert_eq!(
		ciphertext,
		hex(
			"c80edfa32ddf39d5ef00c0b468834279a2e46a1b8049f792f76bfe54b903a9c9a94ac9b47ad2655c5f10f9aef71427e2fc6f9b3f399a221489f16362c703233609d45ac69864e3321cf82935ac4096c86e133314c54019e8ca7980dfa4b9cf1b384c486f3a54c51078158ee5d79de59fbd34d848b3d69550a67646344427ade54b8851ffb598f7f80074b9473c82e2db"
		)
	);
	assert_eq!(tag, hex("652c3fa36b0a7c5b3219fab3a30bc1c4"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jwe_for_the_client_is_opened_by_its_private_key() {
	let pair = RustCryptoKeyGenerator
		.generate(Algorithm::RsaOaep256)
		.await
		.unwrap();
	let mut jwk = pair.public_jwk.to_json();
	jwk["use"] = "enc".into();
	jwk["kid"] = "enc-1".into();
	let keys = set(vec![es_key(), rs_key_for_signing(), jwk]);
	for (alg, algorithm) in [
		(KeyWrapAlg::RsaOaep, Algorithm::RsaOaep),
		(KeyWrapAlg::RsaOaep256, Algorithm::RsaOaep256),
	] {
		for (enc, content) in [
			(ContentEnc::A128CbcHs256, ContentEncryption::A128CbcHs256),
			(ContentEnc::A256Gcm, ContentEncryption::A256Gcm),
		] {
			let with = Encryption { alg, enc };
			let jwe = jose().encrypt(b"secret", Some("JWT"), with, &keys).unwrap();
			let parts: Vec<&str> = jwe.split('.').collect();
			let header: Value = serde_json::from_slice(&unb64(parts[0])).unwrap();
			assert_eq!(
				header,
				json!({"alg": alg.as_str(), "enc": enc.as_str(), "kid": "enc-1", "cty": "JWT"})
			);
			let cek = RustCryptoJose
				.unwrap_cek(algorithm, &pair.private_key, &unb64(parts[1]))
				.unwrap();
			let clear = RustCryptoJose
				.decrypt_content(
					content,
					&cek,
					&unb64(parts[2]),
					parts[0].as_bytes(),
					&unb64(parts[3]),
					&unb64(parts[4]),
				)
				.unwrap();
			assert_eq!(clear, b"secret");
			// Fresh CEK and IV every time.
			assert_ne!(
				jwe,
				jose().encrypt(b"secret", Some("JWT"), with, &keys).unwrap()
			);
		}
	}
}

fn rs_key_for_signing() -> Value {
	let mut key = rs_key();
	key["use"] = "sig".into();
	key
}

#[test]
fn a_set_without_an_encryption_key_cannot_be_used() {
	let with = Encryption {
		alg: KeyWrapAlg::RsaOaep,
		enc: ContentEnc::A256Gcm,
	};
	assert_eq!(
		jose().encrypt(b"x", None, with, &set(vec![es_key(), rs_key_for_signing()])),
		Err(JoseError::NoEncryptionKey)
	);
}

// ---- jwks_uri cache (D-06) ---------------------------------------------

#[derive(Default)]
struct Fetcher {
	documents: Mutex<Vec<Value>>,
	calls: AtomicUsize,
	down: AtomicBool,
}

impl Fetcher {
	fn serving(keys: &[&Value]) -> Arc<Self> {
		let fetcher = Arc::new(Self::default());
		fetcher.publish(keys);
		fetcher
	}

	fn publish(&self, keys: &[&Value]) {
		self.documents.lock().unwrap().push(json!({ "keys": keys }));
	}

	fn calls(&self) -> usize {
		self.calls.load(Ordering::SeqCst)
	}
}

#[async_trait]
impl JwksFetcher for Fetcher {
	async fn fetch(&self, _uri: &AbsoluteUrl) -> Result<Jwks, DomainError> {
		self.calls.fetch_add(1, Ordering::SeqCst);
		if self.down.load(Ordering::SeqCst) {
			return Err(DomainError::unavailable("down"));
		}
		Jwks::from_value(self.documents.lock().unwrap().last().unwrap().clone())
	}
}

fn clock() -> Arc<ManualClock> {
	Arc::new(ManualClock::new(Timestamp::from_epoch_secs(T0)))
}

#[tokio::test]
async fn a_fresh_copy_is_reused_and_a_stale_one_never() {
	let fetcher = Fetcher::serving(&[&rs_key()]);
	let clock = clock();
	let resolver = CachingClientKeys::new(fetcher.clone(), clock.clone());
	let source = ClientKeys::Uri(URI.to_owned());

	assert!(resolver.keys(&source).await.is_ok());
	clock.advance_secs(299);
	assert!(resolver.keys(&source).await.is_ok());
	assert_eq!(fetcher.calls(), 1);

	fetcher.down.store(true, Ordering::SeqCst);
	clock.advance_secs(1);
	assert_eq!(
		resolver.keys(&source).await,
		Err(ClientKeysError::Unavailable)
	);
	assert_eq!(fetcher.calls(), 2);
}

#[tokio::test]
async fn a_refresh_is_limited_in_frequency() {
	let fetcher = Fetcher::serving(&[&rs_key()]);
	let clock = clock();
	let resolver = CachingClientKeys::new(fetcher.clone(), clock.clone());
	let source = ClientKeys::Uri(URI.to_owned());
	resolver.keys(&source).await.unwrap();

	assert_eq!(resolver.refresh(&source).await, Ok(None));
	clock.advance_secs(30);
	assert!(resolver.refresh(&source).await.unwrap().is_some());
	assert_eq!(resolver.refresh(&source).await, Ok(None));
	assert_eq!(fetcher.calls(), 2);
	// A failed refresh counts too and leaves the fresh copy in place.
	fetcher.down.store(true, Ordering::SeqCst);
	clock.advance_secs(30);
	assert_eq!(
		resolver.refresh(&source).await,
		Err(ClientKeysError::Unavailable)
	);
	assert_eq!(resolver.refresh(&source).await, Ok(None));
	assert!(resolver.keys(&source).await.is_ok());
	assert_eq!(fetcher.calls(), 3);
}

#[tokio::test]
async fn keys_by_value_need_no_download() {
	let fetcher = Fetcher::serving(&[&rs_key()]);
	let resolver = CachingClientKeys::new(fetcher.clone(), clock());
	let inline = ClientKeys::Inline(json!({"keys": [es_key()]}));
	assert_eq!(resolver.keys(&inline).await, Ok(set(vec![es_key()])));
	assert_eq!(resolver.refresh(&inline).await, Ok(None));
	assert_eq!(
		resolver.keys(&ClientKeys::None).await,
		Err(ClientKeysError::NoKeys)
	);
	assert_eq!(fetcher.calls(), 0);
}

// ---- Client signatures, request objects and id_token_hint --------------

fn crypto(fetcher: Arc<Fetcher>, clock: Arc<ManualClock>) -> ClientCrypto {
	ClientCrypto::new(jose(), Arc::new(CachingClientKeys::new(fetcher, clock)))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rotated_key_is_fetched_again() {
	let old = Signer::new(Algorithm::Es256, "old").await;
	let new = Signer::new(Algorithm::Es256, "new").await;
	let fetcher = Fetcher::serving(&[&old.jwk]);
	let clock = clock();
	let crypto = crypto(fetcher.clone(), clock.clone());
	let source = ClientKeys::Uri(URI.to_owned());
	let algs = [SigningAlg::Es256];

	assert!(
		crypto
			.verify(&old.jws(&json!({})), &source, &algs)
			.await
			.is_ok()
	);
	fetcher.publish(&[&new.jwk]);
	clock.advance_secs(31);
	assert!(
		crypto
			.verify(&new.jws(&json!({})), &source, &algs)
			.await
			.is_ok()
	);
	assert_eq!(fetcher.calls(), 2);
	// An unknown kid right after does not trigger another download.
	assert_eq!(
		crypto.verify(&old.jws(&json!({})), &source, &algs).await,
		Err(ClientCryptoError::Invalid)
	);
	assert_eq!(fetcher.calls(), 2);
}

fn client(signer: &Signer) -> RegisteredClient {
	RegisteredClient {
		client_id: ClientId::parse("app-web").unwrap(),
		state: ClientState::Active,
		trust: ClientTrust::FirstParty,
		open_registration: false,
		tokens_invalid_before: None,
		redirect_uris: vec!["https://app.yimall.co/callback".to_owned()],
		post_logout_redirect_uris: Vec::new(),
		grant_types: vec!["authorization_code".to_owned()],
		scopes: ScopeSet::parse("openid profile").unwrap(),
		auth_method: AuthMethod::SecretBasic,
		assertion_alg: None,
		keys: ClientKeys::Inline(json!({"keys": [signer.jwk]})),
		id_token_alg: SigningAlg::Rs256,
		id_token_encryption: None,
		userinfo_alg: None,
		userinfo_encryption: None,
		request_object_alg: Some(OptionalAlg::Signed(SigningAlg::Es256)),
	}
}

struct Decrypter(Result<Vec<u8>, DecryptError>);

#[async_trait]
impl RequestObjectDecrypter for Decrypter {
	async fn decrypt(&self, _jwe: &str) -> Result<Vec<u8>, DecryptError> {
		self.0.clone()
	}
}

fn request_objects(decrypted: Result<Vec<u8>, DecryptError>) -> RequestObjects {
	let clock = clock();
	RequestObjects::new(
		crypto(Fetcher::serving(&[&rs_key()]), clock.clone()),
		jose(),
		Arc::new(Decrypter(decrypted)),
		clock,
		ISSUER.to_owned(),
	)
}

fn no_decrypter() -> RequestObjects {
	request_objects(Err(DecryptError::Unavailable))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_signed_or_nested_request_object_gives_its_parameters() {
	let signer = Signer::new(Algorithm::Es256, "k1").await;
	let claims = json!({"client_id": "app-web", "response_type": "code",
		"iss": "app-web", "aud": ISSUER, "exp": T0 + 60, "state": "ro-1"});
	let jws = signer.jws(&claims);
	let opened = no_decrypter()
		.open(&client(&signer), Some("code"), &jws)
		.await
		.unwrap();
	assert_eq!(opened["state"], "ro-1");
	let nested = request_objects(Ok(jws.into_bytes()))
		.open(&client(&signer), Some("code"), "a.b.c.d.e")
		.await
		.unwrap();
	assert_eq!(Value::Object(nested), claims);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_request_objects_are_rejected() {
	let signer = Signer::new(Algorithm::Es256, "k1").await;
	let stranger = Signer::new(Algorithm::Es256, "k1").await;
	let rs = Signer::new(Algorithm::Rs256, "r1").await;
	let client = client(&signer);
	let too_big = signer.jws(&json!({"state": "x".repeat(MAX_JWS_BYTES)}));
	let none = format!("{}.{}.", b64(r#"{"alg":"none"}"#), b64(r#"{"state":"a"}"#));
	for (what, request) in [
		(
			"other client_id",
			signer.jws(&json!({"client_id": "otra-app"})),
		),
		(
			"other response_type",
			signer.jws(&json!({"response_type": "token"})),
		),
		("other issuer", signer.jws(&json!({"iss": "otra-app"}))),
		(
			"other audience",
			signer.jws(&json!({"aud": "https://evil.example.com"})),
		),
		("expired", signer.jws(&json!({"exp": T0}))),
		("not yet valid", signer.jws(&json!({"nbf": T0 + 120}))),
		("nested request", signer.jws(&json!({"request": "a.b.c"}))),
		(
			"nested request_uri",
			signer.jws(&json!({"request_uri": "https://x"})),
		),
		("wrong key", stranger.jws(&json!({}))),
		("unregistered alg", rs.jws(&json!({}))),
		("none", none.clone()),
		("not a JWT", "abc.def".to_owned()),
		("too big", too_big),
	] {
		assert_eq!(
			no_decrypter().open(&client, Some("code"), &request).await,
			Err(RequestObjectError::Invalid),
			"{what}"
		);
	}

	// `none` only for a client that registered it, and then nothing else.
	let mut unsigned = client.clone();
	unsigned.request_object_alg = Some(OptionalAlg::None);
	assert!(no_decrypter().open(&unsigned, None, &none).await.is_ok());
	assert_eq!(
		no_decrypter()
			.open(&unsigned, None, &signer.jws(&json!({})))
			.await,
		Err(RequestObjectError::Invalid)
	);
	// Without a registered algorithm, `none` is still refused.
	let mut any = client.clone();
	any.request_object_alg = None;
	assert!(
		no_decrypter()
			.open(&any, None, &signer.jws(&json!({})))
			.await
			.is_ok()
	);
	assert_eq!(
		no_decrypter().open(&any, None, &none).await,
		Err(RequestObjectError::Invalid)
	);
}

#[tokio::test]
async fn the_decryption_failures_keep_their_meaning() {
	let client = RegisteredClient {
		keys: ClientKeys::None,
		..client(&Signer {
			alg: Algorithm::Es256,
			key: PrivateKeyDer::new(vec![1; 32]).unwrap(),
			jwk: es_key(),
		})
	};
	for (failure, expected) in [
		(DecryptError::Rejected, RequestObjectError::Invalid),
		(DecryptError::Unavailable, RequestObjectError::Unavailable),
	] {
		assert_eq!(
			request_objects(Err(failure))
				.open(&client, None, "a.b.c.d.e")
				.await,
			Err(expected)
		);
	}
}

struct Published(Result<JwkSet, DomainError>);

#[async_trait]
impl IssuerKeys for Published {
	async fn published(&self) -> Result<JwkSet, DomainError> {
		self.0.clone()
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_token_hint_must_be_an_id_token_of_this_issuer() {
	let issuer_key = Signer::new(Algorithm::Es256, "idp").await;
	let stranger = Signer::new(Algorithm::Es256, "idp").await;
	let hints = |keys| IdTokenHints::new(jose(), Arc::new(Published(keys)), ISSUER.to_owned());
	let verifier = hints(Ok(set(vec![issuer_key.jwk.clone()])));
	// Expired long ago: still a hint (FR-030).
	let claims = json!({"iss": ISSUER, "sub": SUB, "aud": "app-web", "iat": 1, "exp": 901});
	let hint = verifier.verify(&issuer_key.jws(&claims)).await.unwrap();
	assert_eq!(hint.sub.as_str(), SUB);
	assert_eq!(hint.audience, ["app-web"]);

	let without = |member: &str| {
		let mut claims = claims.clone();
		claims.as_object_mut().unwrap().remove(member);
		issuer_key.jws(&claims)
	};
	let with = |member: &str, value: Value| {
		let mut claims = claims.clone();
		claims[member] = value;
		issuer_key.jws(&claims)
	};
	let header =
		|typ: &str| issuer_key.sign(json!({"alg": "ES256", "kid": "idp", "typ": typ}), &claims);
	assert!(verifier.verify(&header("JWT")).await.is_ok());
	for (what, token) in [
		("foreign key", stranger.jws(&claims)),
		("tampered", tamper(&issuer_key.jws(&claims), 2)),
		("not a JWT", "abc.def".to_owned()),
		("access token", header("at+jwt")),
		("security event token", header("secevent+jwt")),
		(
			"other issuer",
			with("iss", json!("https://evil.example.com")),
		),
		("sub is not an account", with("sub", json!("app-web"))),
		("no audience", with("aud", json!([]))),
		("no exp", without("exp")),
		("no iat", without("iat")),
	] {
		assert_eq!(
			verifier.verify(&token).await,
			Err(IdTokenHintError::Invalid),
			"{what}"
		);
	}
	assert_eq!(
		hints(Err(DomainError::unavailable("down")))
			.verify(&issuer_key.jws(&claims))
			.await,
		Err(IdTokenHintError::Unavailable)
	);
}
