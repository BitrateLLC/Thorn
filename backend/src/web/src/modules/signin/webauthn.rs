//! Checking what a browser's `navigator.credentials` returns when a passkey is made and
//! when it signs in (WebAuthn level 2). Only what the panel needs: no attestation (any
//! authenticator is accepted), the key as the browser reports it (`getPublicKey()`, a
//! SubjectPublicKeyInfo), and the three algorithms every authenticator offers.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{self, UnparsedPublicKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// COSE algorithm numbers.
pub const ES256: i64 = -7;
pub const EDDSA: i64 = -8;
pub const RS256: i64 = -257;
pub const ALGORITHMS: [i64; 3] = [ES256, EDDSA, RS256];

const FLAG_USER_PRESENT: u8 = 0x01;
const FLAG_USER_VERIFIED: u8 = 0x04;
const FLAG_ATTESTED: u8 = 0x40;

/// The site passkeys belong to: its domain, and the origin pages are served from.
pub struct RelyingParty<'a> {
    pub id: &'a str,
    pub origin: &'a str,
}

#[derive(Deserialize)]
struct ClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(rename = "crossOrigin", default)]
    cross_origin: bool,
}

fn check_client_data(
    raw: &[u8],
    kind: &str,
    challenge: &[u8],
    rp: &RelyingParty<'_>,
) -> Result<(), &'static str> {
    let data: ClientData = serde_json::from_slice(raw).map_err(|_| "clientDataJSON 无法解析")?;
    if data.kind != kind {
        return Err("凭据类型不对");
    }
    let sent = URL_SAFE_NO_PAD
        .decode(data.challenge.trim_end_matches('='))
        .map_err(|_| "challenge 格式不对")?;
    if !crate::shared::security::constant_time_eq(&sent, challenge) {
        return Err("challenge 不匹配，请重试");
    }
    if data.origin != rp.origin || data.cross_origin {
        return Err("页面地址和登录设置里的面板地址不一致");
    }
    Ok(())
}

struct AuthenticatorData {
    sign_count: u32,
    credential_id: Option<Vec<u8>>,
}

fn parse_authenticator_data(
    raw: &[u8],
    rp: &RelyingParty<'_>,
) -> Result<AuthenticatorData, &'static str> {
    if raw.len() < 37 {
        return Err("authenticatorData 太短");
    }
    if raw[..32] != Sha256::digest(rp.id.as_bytes())[..] {
        return Err("凭据不属于这个站点");
    }
    let flags = raw[32];
    if flags & FLAG_USER_PRESENT == 0 || flags & FLAG_USER_VERIFIED == 0 {
        return Err("验证器没有验证用户本人");
    }
    let sign_count = u32::from_be_bytes([raw[33], raw[34], raw[35], raw[36]]);
    let credential_id = if flags & FLAG_ATTESTED != 0 {
        // AAGUID (16), credential id length (2), credential id.
        let rest = raw.get(37 + 16..).ok_or("authenticatorData 太短")?;
        let len = usize::from(u16::from_be_bytes([
            *rest.first().ok_or("authenticatorData 太短")?,
            *rest.get(1).ok_or("authenticatorData 太短")?,
        ]));
        Some(
            rest.get(2..2 + len)
                .ok_or("authenticatorData 太短")?
                .to_vec(),
        )
    } else {
        None
    };
    Ok(AuthenticatorData {
        sign_count,
        credential_id,
    })
}

/// One DER element: its tag, its contents and what follows it.
fn der(input: &[u8]) -> Result<(u8, &[u8], &[u8]), &'static str> {
    let bad = "公钥格式不对";
    let (&tag, rest) = input.split_first().ok_or(bad)?;
    let (&first, rest) = rest.split_first().ok_or(bad)?;
    let (len, rest) = match first {
        n if n < 0x80 => (usize::from(n), rest),
        0x81 => (usize::from(*rest.first().ok_or(bad)?), &rest[1..]),
        0x82 => {
            let bytes = rest.get(..2).ok_or(bad)?;
            (
                usize::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                &rest[2..],
            )
        }
        _ => return Err(bad),
    };
    let content = rest.get(..len).ok_or(bad)?;
    Ok((tag, content, &rest[len..]))
}

const OID_EC_PUBLIC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const OID_ED25519: &[u8] = &[0x2b, 0x65, 0x70];
const OID_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];

/// The key inside a SubjectPublicKeyInfo, in the form ring takes for `algorithm`: the
/// uncompressed point for ES256, the 32 bytes for EdDSA, the PKCS#1 key for RS256.
fn key_from_spki(spki: &[u8], algorithm: i64) -> Result<&[u8], &'static str> {
    let bad = "公钥格式不对";
    let (tag, info, _) = der(spki)?;
    if tag != 0x30 {
        return Err(bad);
    }
    let (tag, alg_id, rest) = der(info)?;
    let (bit_tag, bits, _) = der(rest)?;
    if tag != 0x30 || bit_tag != 0x03 {
        return Err(bad);
    }
    let (oid_tag, oid, params) = der(alg_id)?;
    if oid_tag != 0x06 {
        return Err(bad);
    }
    let (&unused, key) = bits.split_first().ok_or(bad)?;
    if unused != 0 {
        return Err(bad);
    }
    let matches = match algorithm {
        ES256 => {
            oid == OID_EC_PUBLIC_KEY
                && der(params).is_ok_and(|(t, curve, _)| t == 0x06 && curve == OID_P256)
                && key.len() == 65
                && key[0] == 0x04
        }
        EDDSA => oid == OID_ED25519 && key.len() == 32,
        RS256 => oid == OID_RSA,
        _ => return Err("不支持这种签名算法"),
    };
    if matches { Ok(key) } else { Err(bad) }
}

fn verify_signature(
    algorithm: i64,
    spki: &[u8],
    message: &[u8],
    sig: &[u8],
) -> Result<(), &'static str> {
    let key = key_from_spki(spki, algorithm)?;
    let alg: &dyn signature::VerificationAlgorithm = match algorithm {
        ES256 => &signature::ECDSA_P256_SHA256_ASN1,
        EDDSA => &signature::ED25519,
        RS256 => &signature::RSA_PKCS1_2048_8192_SHA256,
        _ => return Err("不支持这种签名算法"),
    };
    UnparsedPublicKey::new(alg, key)
        .verify(message, sig)
        .map_err(|_| "签名校验失败")
}

/// A new passkey, as the browser reported it.
pub struct Registration<'a> {
    pub client_data_json: &'a [u8],
    pub authenticator_data: &'a [u8],
    pub credential_id: &'a [u8],
    pub public_key: &'a [u8],
    pub algorithm: i64,
}

/// Checks a new passkey against the challenge the panel handed out.
pub fn verify_registration(
    rp: &RelyingParty<'_>,
    challenge: &[u8],
    reg: &Registration<'_>,
) -> Result<(), &'static str> {
    check_client_data(reg.client_data_json, "webauthn.create", challenge, rp)?;
    let data = parse_authenticator_data(reg.authenticator_data, rp)?;
    if data.credential_id.as_deref() != Some(reg.credential_id) {
        return Err("凭据 ID 不一致");
    }
    key_from_spki(reg.public_key, reg.algorithm)?;
    Ok(())
}

/// A sign-in with a passkey, as the browser reported it.
pub struct Assertion<'a> {
    pub client_data_json: &'a [u8],
    pub authenticator_data: &'a [u8],
    pub signature: &'a [u8],
}

/// Checks a sign-in with a stored passkey. Returns its new signature counter.
pub fn verify_assertion(
    rp: &RelyingParty<'_>,
    challenge: &[u8],
    public_key: &[u8],
    algorithm: i64,
    stored_count: u32,
    a: &Assertion<'_>,
) -> Result<u32, &'static str> {
    check_client_data(a.client_data_json, "webauthn.get", challenge, rp)?;
    let data = parse_authenticator_data(a.authenticator_data, rp)?;
    let mut message = a.authenticator_data.to_vec();
    message.extend_from_slice(&Sha256::digest(a.client_data_json));
    verify_signature(algorithm, public_key, &message, a.signature)?;
    // Authenticators that count (most hardware keys; synced passkeys send 0) must count
    // up: a counter that went back is a copy of the key.
    if (stored_count != 0 || data.sign_count != 0) && data.sign_count <= stored_count {
        return Err("这个 Passkey 的签名计数倒退了，可能被复制过");
    }
    Ok(data.sign_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, Ed25519KeyPair, KeyPair};

    const RP: RelyingParty<'static> = RelyingParty {
        id: "panel.example.com",
        origin: "https://panel.example.com",
    };

    fn p256_spki(point: &[u8]) -> Vec<u8> {
        let mut spki = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        spki.extend_from_slice(point);
        spki
    }

    fn ed25519_spki(key: &[u8]) -> Vec<u8> {
        let mut spki = vec![
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
        ];
        spki.extend_from_slice(key);
        spki
    }

    fn client_data(kind: &str, challenge: &[u8], origin: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "type": kind,
            "challenge": URL_SAFE_NO_PAD.encode(challenge),
            "origin": origin,
        }))
        .unwrap()
    }

    fn auth_data(rp_id: &str, flags: u8, count: u32, credential: Option<&[u8]>) -> Vec<u8> {
        let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
        data.push(flags);
        data.extend_from_slice(&count.to_be_bytes());
        if let Some(id) = credential {
            data.extend_from_slice(&[0u8; 16]);
            data.extend_from_slice(&(id.len() as u16).to_be_bytes());
            data.extend_from_slice(id);
            data.extend_from_slice(&[0xa0]); // the COSE key; not read
        }
        data
    }

    #[test]
    fn a_passkey_registers_and_signs_in_with_es256_and_eddsa() {
        let rng = SystemRandom::new();
        let p256 = EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
                .unwrap()
                .as_ref(),
            &rng,
        )
        .unwrap();
        let ed = Ed25519KeyPair::from_pkcs8(Ed25519KeyPair::generate_pkcs8(&rng).unwrap().as_ref())
            .unwrap();
        let p256_key = p256_spki(p256.public_key().as_ref());
        let ed_key = ed25519_spki(ed.public_key().as_ref());
        type Signer<'a> = &'a dyn Fn(&[u8]) -> Vec<u8>;
        let sign: [(i64, &[u8], Signer<'_>); 2] = [
            (ES256, &p256_key, &|m| {
                p256.sign(&rng, m).unwrap().as_ref().to_vec()
            }),
            (EDDSA, &ed_key, &|m| ed.sign(m).as_ref().to_vec()),
        ];
        for (algorithm, key, sign) in sign {
            let challenge = b"registration-challenge";
            let reg = |client: &[u8], data: &[u8]| {
                verify_registration(
                    &RP,
                    challenge,
                    &Registration {
                        client_data_json: client,
                        authenticator_data: data,
                        credential_id: b"cred-1",
                        public_key: key,
                        algorithm,
                    },
                )
            };
            let client = client_data("webauthn.create", challenge, RP.origin);
            reg(&client, &auth_data(RP.id, 0x45, 0, Some(b"cred-1"))).unwrap();
            // Another site, another page, another challenge, no user verification.
            assert!(
                reg(
                    &client,
                    &auth_data("evil.example", 0x45, 0, Some(b"cred-1"))
                )
                .is_err()
            );
            let elsewhere = client_data("webauthn.create", challenge, "https://evil.example");
            assert!(reg(&elsewhere, &auth_data(RP.id, 0x45, 0, Some(b"cred-1"))).is_err());
            let stale = client_data("webauthn.create", b"old", RP.origin);
            assert!(reg(&stale, &auth_data(RP.id, 0x45, 0, Some(b"cred-1"))).is_err());
            assert!(reg(&client, &auth_data(RP.id, 0x41, 0, Some(b"cred-1"))).is_err());
            assert!(reg(&client, &auth_data(RP.id, 0x45, 0, Some(b"cred-2"))).is_err());

            let challenge = b"login-challenge";
            let client = client_data("webauthn.get", challenge, RP.origin);
            let check = |data: &[u8], sig: &[u8], stored: u32| {
                verify_assertion(
                    &RP,
                    challenge,
                    key,
                    algorithm,
                    stored,
                    &Assertion {
                        client_data_json: &client,
                        authenticator_data: data,
                        signature: sig,
                    },
                )
            };
            let signed = |data: &[u8]| {
                let mut message = data.to_vec();
                message.extend_from_slice(&Sha256::digest(&client));
                sign(&message)
            };
            let data = auth_data(RP.id, 0x05, 7, None);
            assert_eq!(check(&data, &signed(&data), 3), Ok(7));
            // A counter that does not move up, a signature over something else.
            assert!(check(&data, &signed(&data), 7).is_err());
            let other = auth_data(RP.id, 0x05, 8, None);
            assert!(check(&other, &signed(&data), 3).is_err());
            // Synced passkeys do not count at all.
            let synced = auth_data(RP.id, 0x05, 0, None);
            assert_eq!(check(&synced, &signed(&synced), 0), Ok(0));
        }
    }

    #[test]
    fn keys_must_be_what_their_algorithm_says() {
        let point = [0x04; 65];
        assert!(key_from_spki(&p256_spki(&point), ES256).is_ok());
        assert!(key_from_spki(&p256_spki(&point), EDDSA).is_err());
        assert!(key_from_spki(&ed25519_spki(&[1; 32]), ES256).is_err());
        assert!(key_from_spki(&ed25519_spki(&[1; 32]), 42).is_err());
        assert!(key_from_spki(&[0x30, 0x05, 0x01], ES256).is_err());
    }
}
