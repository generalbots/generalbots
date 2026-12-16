//! Core crypto/codec vectors and #2530 corpus tests.

use crate::codec::{
    b64, canonical, flip_b64, hex, iso_add_days, iso_from_epoch, parse_iso, unb64,
};
use crate::crypto::{aes256_gcm_decrypt, aes256_gcm_encrypt, scrypt, sha256};
use crate::largefile::{build_manifest, build_payload, self_test, PyRandom};
use crate::tests_common::TempDir;
use serde_json::json;

#[test]
fn test_sha256_and_base64_vectors() -> Result<(), String> {
    assert_eq!(
        hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(b64(b"hello"), "aGVsbG8=");
    assert_eq!(unb64("aGVsbG8=")?, b"hello".to_vec());
    assert_eq!(flip_b64("aGVsbG8=")?, "aWVsbG8=");
    assert!(unb64("!!!!").is_err());
    Ok(())
}

#[test]
fn test_scrypt_vector() -> Result<(), String> {
    let derived = scrypt(b"passphrase", b"0123456789abcdef", 1 << 14, 8, 1, 32);
    assert_eq!(
        hex(&derived),
        "8d68d51f189aaa0d37eb6aea7629b72ccb714add60f5211c4382ed7ad044faad"
    );
    Ok(())
}

#[test]
fn test_aes256_gcm_vector_and_tamper() -> Result<(), String> {
    let key = [0u8; 32];
    let nonce = [0u8; 12];
    let sealed = aes256_gcm_encrypt(&key, &nonce, b"hello", b"aad");
    assert_eq!(hex(&sealed), "a6c22c51225101c2756c5c8f3dbe626c18021c5f4e");
    let opened = aes256_gcm_decrypt(&key, &nonce, &sealed, b"aad").map_err(|e| e)?;
    assert_eq!(opened, b"hello".to_vec());
    assert!(aes256_gcm_decrypt(&key, &nonce, &sealed, b"other").is_err());
    let mut tampered = sealed.clone();
    tampered[0] ^= 1;
    assert!(aes256_gcm_decrypt(&key, &nonce, &tampered, b"aad").is_err());
    Ok(())
}

#[test]
fn test_time_and_canonical_json() -> Result<(), String> {
    let stamp = "2026-12-15T00:00:00Z";
    let epoch = parse_iso(stamp)?;
    assert_eq!(iso_from_epoch(epoch), stamp);
    assert_eq!(iso_add_days(stamp, -1)?, "2026-12-14T00:00:00Z");
    assert!(parse_iso("2026-02-30T00:00:00Z").is_err());
    let value = json!({"b": 1, "a": "x\ny"});
    assert_eq!(canonical(&value), "{\"a\":\"x\\ny\",\"b\":1}");
    Ok(())
}

#[test]
fn test_python_random_sequence() {
    let mut rng = PyRandom::seed(2530);
    assert_eq!(hex(&rng.randbytes(8)), "981c5c811a455ee0");
    let mut rng = PyRandom::seed(2530);
    assert_eq!(rng.next_u32(), 0x815c_1c98);
}

#[test]
fn test_largefile_corpus_self_test() {
    assert_eq!(self_test(), 0);
}

#[test]
fn test_largefile_payload_is_deterministic() -> Result<(), String> {
    let temp = TempDir::new()?;
    let a = build_payload("docx", 12_000, 2530, &temp.path().join("a.docx"))?;
    let b = build_payload("docx", 12_000, 2530, &temp.path().join("b.docx"))?;
    let c = build_payload("docx", 12_000, 2531, &temp.path().join("c.docx"))?;
    assert_eq!(a.get("size_bytes"), Some(&json!(12_000)));
    assert_eq!(a.get("sha256"), b.get("sha256"));
    assert_ne!(a.get("sha256"), c.get("sha256"));
    let manifest_a = build_manifest(&[a.clone()])?;
    let manifest_b = build_manifest(&[a])?;
    assert_eq!(manifest_a, manifest_b);
    assert!(manifest_a.contains("\"compression\": \"ZIP_STORED\""));
    Ok(())
}
