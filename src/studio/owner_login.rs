//! Cloud Studio compares the configured credentials in memory. Session tokens are independent.
use sha2::{Digest, Sha256};
use subtle::{Choice, ConstantTimeEq};
use zeroize::Zeroizing;

const USERNAME_BYTES: usize = 64;
const PASSWORD_BYTES: usize = 256;

pub(super) struct OwnerLogin {
    username: Padded<USERNAME_BYTES>,
    password: Padded<PASSWORD_BYTES>,
}

impl OwnerLogin {
    pub(super) fn configured(username: &str, password: &str) -> Option<Self> {
        let valid_username = !username.is_empty()
            && username.len() <= USERNAME_BYTES
            && !username
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control());
        if !valid_username || !valid_password(username, password) {
            return None;
        }
        Some(Self {
            username: Padded::new(username),
            password: Padded::new(password),
        })
    }

    pub(super) fn accepts(&self, username: &str, password: &str) -> bool {
        bool::from(self.username.matches(username) & self.password.matches(password))
    }
}

struct Padded<const N: usize> {
    length: usize,
    bytes: Zeroizing<[u8; N]>,
}

impl<const N: usize> Padded<N> {
    fn new(text: &str) -> Self {
        let length = text.len();
        let capped = length.min(N);
        let mut bytes = Zeroizing::new([0; N]);
        bytes[..capped].copy_from_slice(&text.as_bytes()[..capped]);
        Self { length, bytes }
    }

    fn matches(&self, candidate: &str) -> Choice {
        let other = Self::new(candidate);
        self.length.ct_eq(&other.length) & self.bytes[..].ct_eq(&other.bytes[..])
    }
}

fn valid_password(username: &str, password: &str) -> bool {
    if password.len() > PASSWORD_BYTES
        || password.chars().count() < 16
        || password.chars().any(char::is_control)
        || password.eq_ignore_ascii_case(username)
        || password
            .strip_prefix("imaginarium-v1.")
            .is_some_and(|tail| {
                tail.len() == 64 && tail.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
    {
        return false;
    }
    let mut distinct = ['\0'; 6];
    let mut count = 0;
    for ch in password.chars() {
        if !distinct[..count].contains(&ch) {
            distinct[count] = ch;
            count += 1;
            if count == distinct.len() {
                break;
            }
        }
    }
    if count < distinct.len() {
        return false;
    }
    // Catch common placeholders with an appended date, digits or punctuation.
    let base = Zeroizing::new(
        password
            .chars()
            .filter(|ch| !ch.is_ascii_digit() && !ch.is_ascii_punctuation() && !ch.is_whitespace())
            .map(|ch| ch.to_ascii_lowercase())
            .collect::<String>(),
    );
    if [
        "password",
        "passwordpassword",
        "administrator",
        "letmein",
        "changeme",
        "qwerty",
        "correcthorsebatterystaple",
        "imaginarium",
        "qwertyuiopasdfgh",
        "abcdefghijklmnop",
    ]
    .contains(&base.as_str())
    {
        return false;
    }
    ![
        "1234567890123456789012345678901234567890",
        "0123456789012345678901234567890123456789",
        "9876543210987654321098765432109876543210",
    ]
    .iter()
    .any(|sequence| sequence.contains(password))
}

pub(super) fn session_hash(version: &str, token: &str) -> Option<String> {
    if token.len() != 64
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    let mut digest = Sha256::new();
    digest.update(b"imaginarium-studio-session-v2\0");
    digest.update(version.as_bytes());
    digest.update(b"\0");
    digest.update(token.as_bytes());
    Some(hex(&digest.finalize()))
}

pub(super) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(out, "{byte:02x}").expect("writing to a String cannot fail");
    }
    out
}
