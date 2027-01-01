//! Secrets that a browser or a program shows to prove who it is.

use sha2::{Digest, Sha256};

/// A new secret of 256 random bits, as 64 characters.
pub fn new_token() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("The system gives no random numbers: {e}"))?;
    Ok(hex(&bytes))
}

/// What may be kept of a secret. The secret cannot be worked out from it. Only
/// for long random ones: for passwords this would be far too quick.
pub fn fingerprint(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_and_never_the_same() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert!(a.len() == 64 && a != b);
        assert_eq!(fingerprint("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
