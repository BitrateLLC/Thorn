//! The codes of cards that each have their own.
use crate::shared::security::sha256_hex;
use rand::RngCore;

/// Digits and letters without I, L, O and U, which are easily misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 80 random bits.
const LEN: usize = 16;

/// `XXXX-XXXX-XXXX-XXXX`
pub fn generate() -> String {
    let mut bytes = [0u8; LEN];
    rand::rng().fill_bytes(&mut bytes);
    let mut code = String::with_capacity(LEN + 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            code.push('-');
        }
        code.push(ALPHABET[usize::from(b % 32)] as char);
    }
    code
}

/// What is kept of a code. The way it was typed does not matter: case, dashes, spaces, and
/// letters taken for digits.
pub fn hash(raw: &str) -> String {
    let plain: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect();
    sha256_hex(&plain)
}

/// The last characters, by which a card is recognised.
pub fn tail(code: &str) -> &str {
    &code[code.len().saturating_sub(4)..]
}

/// How orders and pages name such a card.
pub fn label(tail: &str) -> String {
    format!("****-{tail}")
}

/// Shared codes are compared without case and stored in upper case.
pub fn normalize_shared(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_recognised_however_they_are_typed() {
        let code = generate();
        assert_eq!(code.len(), 19);
        assert_ne!(code, generate());
        assert_eq!(hash(&code), hash(&code.to_lowercase().replace('-', " ")));
        assert_eq!(hash("O0Il-1abc"), hash("00111ABC"));
        assert_eq!(tail("AAAA-BBBB-CCCC-DDDD"), "DDDD");
    }
}
