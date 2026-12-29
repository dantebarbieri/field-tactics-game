//! Small helpers: room codes, tokens, name cleaning.

use rand::Rng;
use uuid::Uuid;

/// No `I`, `L`, `O`, `0` or `1`: easy to read out loud and to type from a screen.
pub const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const CODE_LEN: usize = 5;
const TOKEN_BYTES: usize = 24;

pub fn generate_code(rng: &mut impl Rng) -> String {
    (0..CODE_LEN)
        .map(|_| CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())] as char)
        .collect()
}

/// Upper-cases and trims a code typed by a person; `None` when it cannot be a room code.
pub fn normalize_code(input: &str) -> Option<String> {
    let code = input.trim().to_ascii_uppercase();
    let valid = code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b));
    valid.then_some(code)
}

/// A party id from a link: a hyphenated UUID. `None` for anything else.
pub fn parse_party_id(input: &str) -> Option<Uuid> {
    let party = Uuid::try_parse(input).ok()?;
    // The parser also takes the braced, URN and unhyphenated forms.
    input
        .eq_ignore_ascii_case(&party.to_string())
        .then_some(party)
}

/// 192 random bits as 48 hex characters.
pub fn generate_token() -> String {
    let mut bytes = [0u8; TOKEN_BYTES];
    rand::rng().fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a bearer token, as hex: what a room keeps and stores instead
/// of the token.
pub fn hash_token(token: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Compares secrets without stopping at the first difference.
pub fn tokens_match(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// Makes a display name safe to store and show: whitespace runs (including
/// tabs and newlines) become one space, other control and invisible
/// characters are dropped, and the result is cut to `max_chars` characters.
/// An empty result becomes `fallback`.
pub fn sanitize_name(raw: &str, max_chars: usize, fallback: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    let mut pending_space = false;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
            continue;
        }
        if ch.is_control() || is_invisible(ch) {
            continue;
        }
        let needed = 1 + usize::from(pending_space);
        if count + needed > max_chars {
            break;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(ch);
        count += needed;
    }
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_unambiguous_alphabet() {
        let mut rng = rand::rng();
        for _ in 0..500 {
            let code = generate_code(&mut rng);
            assert_eq!(code.len(), CODE_LEN);
            assert!(code.bytes().all(|b| CODE_ALPHABET.contains(&b)), "{code}");
            assert!(!code.contains(['I', 'L', 'O', '0', '1']));
        }
    }

    #[test]
    fn codes_are_spread_out() {
        let mut rng = rand::rng();
        let codes: std::collections::HashSet<String> =
            (0..200).map(|_| generate_code(&mut rng)).collect();
        assert!(codes.len() > 195);
    }

    #[test]
    fn normalize_code_accepts_only_valid_codes() {
        assert_eq!(normalize_code(" k7qxd "), Some("K7QXD".to_string()));
        assert_eq!(normalize_code("K7QX"), None);
        assert_eq!(normalize_code("K7QXDD"), None);
        assert_eq!(normalize_code("K7QX0"), None);
        assert_eq!(normalize_code("K7QXI"), None);
        assert_eq!(normalize_code(""), None);
        assert_eq!(normalize_code("K7QX\u{e9}"), None);
    }

    #[test]
    fn party_ids_are_hyphenated_uuids() {
        let id = "3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90";
        assert_eq!(parse_party_id(id).unwrap().to_string(), id);
        assert_eq!(parse_party_id(&id.to_uppercase()), parse_party_id(id));
        assert_eq!(parse_party_id(&id.replace('-', "")), None);
        assert_eq!(parse_party_id(&format!("{{{id}}}")), None);
        assert_eq!(parse_party_id("K7QXD"), None);
        assert_eq!(parse_party_id(""), None);
    }

    #[test]
    fn tokens_are_long_hex_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 48);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        assert!(tokens_match(&a, &a.clone()));
        assert!(!tokens_match(&a, &b));
        assert!(!tokens_match(&a, &a[..47]));
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(sanitize_name("  Alice  ", 24, "Player"), "Alice");
        assert_eq!(sanitize_name("Al\u{0}ice\u{7}", 24, "Player"), "Alice");
        assert_eq!(sanitize_name("Mary \t\n  Jane", 24, "Player"), "Mary Jane");
        assert_eq!(
            sanitize_name("A\u{200B}B\u{202E}C\u{FEFF}", 24, "Player"),
            "ABC"
        );
        assert_eq!(sanitize_name("   ", 24, "Player"), "Player");
        assert_eq!(sanitize_name("\u{200B}\u{1}", 24, "Spectator"), "Spectator");
        assert_eq!(sanitize_name("<b>x</b>", 24, "Player"), "<b>x</b>");
    }

    #[test]
    fn names_are_cut_by_characters_not_bytes() {
        assert_eq!(sanitize_name("abcdefghij", 5, "P"), "abcde");
        assert_eq!(
            sanitize_name("\u{e9}\u{e9}\u{e9}\u{e9}", 3, "P"),
            "\u{e9}\u{e9}\u{e9}"
        );
        // A trailing space never survives the cut.
        assert_eq!(sanitize_name("abcd efgh", 5, "P"), "abcd");
        assert_eq!(sanitize_name("abcd efgh", 6, "P"), "abcd e");
    }
}
