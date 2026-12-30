use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{ARGON2ID_IDENT, Algorithm, Argon2, Params, Version};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// What OWASP recommends for Argon2id: 19 MiB, two passes, one lane.
const ARGON2_MEMORY_KIB: u32 = 19 * 1024;
const ARGON2_PASSES: u32 = 2;
const ARGON2_LANES: u32 = 1;
/// Hashes worked out at once, at most; each holds [`ARGON2_MEMORY_KIB`] while it runs.
const MAX_HASHING: usize = 4;

pub fn generate_machine_token() -> String {
    generate_prefixed_token("thorn_", 24)
}

pub fn generate_access_token() -> String {
    generate_prefixed_token("thorn_at_", 32)
}

pub fn random_hex(bytes: usize) -> String {
    generate_prefixed_token("", bytes)
}

pub fn generate_sub_token() -> String {
    generate_prefixed_token("", 24)
}

pub fn generate_order_no() -> String {
    let ts = chrono::Utc::now().format("%Y%m%d%H%M%S");
    let mut tail = [0u8; 4];
    rand::rng().fill_bytes(&mut tail);
    let mut hex = String::with_capacity(8);
    encode_hex_into(&tail, &mut hex);
    format!("TH{ts}{}", hex.to_ascii_uppercase())
}

pub fn generate_uuid_v4() -> String {
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0],
        b[1],
        b[2],
        b[3],
        b[4],
        b[5],
        b[6],
        b[7],
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    )
}

pub fn generate_base64_bytes(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::rng().fill_bytes(&mut bytes);
    base64_encode(&bytes)
}

pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Generates a URL/shell-friendly strong random password of `len` characters.
pub fn generate_random_password(len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut bytes = vec![0u8; len];
    rand::rng().fill_bytes(&mut bytes);
    bytes
        .into_iter()
        .map(|b| CHARSET[(b as usize) % CHARSET.len()] as char)
        .collect()
}

fn generate_prefixed_token(prefix: &str, random_bytes: usize) -> String {
    let mut bytes = vec![0u8; random_bytes];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + random_bytes * 2);
    out.push_str(prefix);
    encode_hex_into(&bytes, &mut out);
    out
}

pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    encode_hex_into(&digest, &mut out);
    out
}

/// One of the [`MAX_HASHING`] places, until dropped.
struct HashingSlot;

static HASHING: Mutex<usize> = Mutex::new(0);
static HASHING_DONE: Condvar = Condvar::new();

impl HashingSlot {
    /// Waits for a free place, so that a rush of logins takes longer rather than all the
    /// memory. More at once than there are cores would not be any faster.
    fn wait() -> Self {
        static PLACES: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
            std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_HASHING))
        });
        let running = HASHING.lock().unwrap_or_else(|e| e.into_inner());
        let mut running = HASHING_DONE
            .wait_while(running, |n| *n >= *PLACES)
            .unwrap_or_else(|e| e.into_inner());
        *running += 1;
        Self
    }
}

impl Drop for HashingSlot {
    fn drop(&mut self) {
        *HASHING.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        HASHING_DONE.notify_one();
    }
}

fn argon2id() -> Argon2<'static> {
    let params = Params::new(ARGON2_MEMORY_KIB, ARGON2_PASSES, ARGON2_LANES, None)
        .expect("valid Argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Salted Argon2id password hash (`$argon2id$v=19$m=…,t=…,p=…$<salt>$<hash>`).
pub fn hash_password(password: &str) -> String {
    let mut salt = [0u8; 16];
    rand::rng().fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).expect("16 bytes make a valid salt");
    let _slot = HashingSlot::wait();
    argon2id()
        .hash_password(password.as_bytes(), &salt)
        .expect("hashing with valid parameters")
        .to_string()
}

/// Whether a hash is weaker than new ones are: made with PBKDF2, or with less memory or
/// fewer passes.
pub fn needs_rehash(stored: &str) -> bool {
    PasswordHash::new(stored)
        .ok()
        .filter(|hash| hash.algorithm == ARGON2ID_IDENT)
        .and_then(|hash| Params::try_from(&hash).ok())
        .is_none_or(|p| p.m_cost() < ARGON2_MEMORY_KIB || p.t_cost() < ARGON2_PASSES)
}

/// Takes as long as checking a password, for when there is none to check: a quick answer
/// would tell that the account does not exist.
pub fn verify_nothing(password: &str) {
    static HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    verify_password(password, HASH.get_or_init(|| hash_password("")));
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    if stored.starts_with("$argon2id$") {
        let Ok(hash) = PasswordHash::new(stored) else {
            return false;
        };
        let _slot = HashingSlot::wait();
        return argon2id()
            .verify_password(password.as_bytes(), &hash)
            .is_ok();
    }
    verify_pbkdf2(password, stored)
}

/// Checks a hash from before Argon2id (`$pbkdf2-sha256$<iters>$<salt_hex>$<dk_hex>`). The
/// next sign-in with the password replaces it, see [`needs_rehash`].
fn verify_pbkdf2(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 5 || !parts[0].is_empty() || parts[1] != "pbkdf2-sha256" {
        return false;
    }
    let Ok(iters) = parts[2].parse::<u32>() else {
        return false;
    };
    if iters == 0 || iters > 2_000_000 {
        return false;
    }
    let (Some(salt), Some(expected)) = (decode_hex(parts[3]), decode_hex(parts[4])) else {
        return false;
    };
    if expected.len() != 32 {
        return false;
    }
    let actual = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iters);
    constant_time_eq(&actual, &expected)
}

/// Limits how often something may be tried within a sliding window, in memory.
#[derive(Clone)]
pub struct AttemptLimiter {
    window: Duration,
    max_attempts: usize,
    buckets: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
}

impl AttemptLimiter {
    pub fn new(window: Duration, max_attempts: usize) -> Self {
        Self {
            window,
            max_attempts,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Counts an attempt; false once `key` has none left. Call it before checking what was
    /// sent: counting failures afterwards would let any number of requests through that
    /// arrive at once.
    pub fn attempt(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut buckets = self.lock();
        let expire = |q: &mut VecDeque<Instant>| {
            while q
                .front()
                .is_some_and(|&at| now.duration_since(at) >= self.window)
            {
                q.pop_front();
            }
        };
        if buckets.len() > 10_000 {
            buckets.retain(|_, q| {
                expire(q);
                !q.is_empty()
            });
        }
        let q = buckets.entry(key.to_string()).or_default();
        expire(q);
        if q.len() >= self.max_attempts {
            return false;
        }
        q.push_back(now);
        true
    }

    /// Takes the last attempt back: it was fine.
    pub fn forgive(&self, key: &str) {
        if let Some(q) = self.lock().get_mut(key) {
            q.pop_back();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, VecDeque<Instant>>> {
        self.buckets.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn reset(&self, key: &str) {
        self.lock().remove(key);
    }
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let mut out = [0u8; 32];
    out.copy_from_slice(&outer.finalize());
    out
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    let rounds = std::num::NonZeroU32::new(iterations).unwrap_or(std::num::NonZeroU32::MIN);
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        salt,
        password,
        &mut out,
    );
    out
}

fn encode_hex_into(bytes: &[u8], out: &mut String) {
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.chunks_exact(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_round_trip() {
        let hashed = hash_password("S3cur3!Pass");
        assert!(
            hashed.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{hashed}"
        );
        assert_ne!(hashed, hash_password("S3cur3!Pass"), "salted");
        assert!(verify_password("S3cur3!Pass", &hashed));
        assert!(!verify_password("wrong-pass", &hashed));
    }

    #[test]
    fn attempts_run_out_and_come_back() {
        let limiter = AttemptLimiter::new(Duration::from_secs(60), 2);
        assert!(limiter.attempt("a") && limiter.attempt("a"));
        assert!(!limiter.attempt("a") && limiter.attempt("b"));
        limiter.forgive("a");
        assert!(limiter.attempt("a") && !limiter.attempt("a"));
        limiter.reset("a");
        assert!(limiter.attempt("a"));
        let none = AttemptLimiter::new(Duration::ZERO, 1);
        assert!(none.attempt("a") && none.attempt("a"));
    }

    #[test]
    fn older_hashes_still_work_and_are_due_for_a_new_one() {
        let salt = [7u8; 16];
        let hex = |b: &[u8]| {
            let mut s = String::new();
            encode_hex_into(b, &mut s);
            s
        };
        let pbkdf2 = format!(
            "$pbkdf2-sha256$600000${}${}",
            hex(&salt),
            hex(&pbkdf2_hmac_sha256(b"secret", &salt, 600_000))
        );
        // The same algorithm with less memory; the parameters come from the hash.
        let weaker = Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(1024, 2, 1, None).unwrap(),
        )
        .hash_password(b"secret", &SaltString::encode_b64(&salt).unwrap())
        .unwrap()
        .to_string();
        for old in [pbkdf2, weaker] {
            assert!(verify_password("secret", &old), "{old}");
            assert!(!verify_password("other", &old), "{old}");
            assert!(needs_rehash(&old), "{old}");
        }
        assert!(!needs_rehash(&hash_password("secret")));
        for broken in ["", "$argon2id$", "$argon2id$v=19$m=19456,t=2,p=1$x"] {
            assert!(!verify_password("secret", broken) && needs_rehash(broken));
        }
    }

    #[test]
    fn a_rush_of_logins_waits_its_turn() {
        let hash = hash_password("secret");
        std::thread::scope(|s| {
            let checks: Vec<_> = (0..24)
                .map(|_| s.spawn(|| verify_password("secret", &hash)))
                .collect();
            while !checks.iter().all(|c| c.is_finished()) {
                assert!(*HASHING.lock().unwrap() <= MAX_HASHING);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(checks.into_iter().all(|c| c.join().unwrap()));
        });
    }
}
