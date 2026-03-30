//! RSA encryption for the captive portal login flow.
//!
//! The portal's JavaScript uses a custom `BigInt` implementation, but the actual
//! algorithm is plain modular exponentiation over 16-bit words.

use num_bigint::BigUint;

use crate::error::LoginError;

const BI_RADIX_BITS: u32 = 16;
const BI_RADIX: u64 = 1 << BI_RADIX_BITS;
const MAX_DIGIT_VAL: u64 = BI_RADIX - 1;

/// Split a hex string into JS-compatible 16-bit words, least significant first.
fn hex_words(value: &str) -> Vec<u16> {
    let mut words = Vec::new();
    let chars: Vec<char> = value.chars().collect();
    let len = chars.len();

    let mut end = len;
    while end > 0 {
        let start = end.saturating_sub(4);
        let chunk: String = chars[start..end].iter().collect();
        words.push(u16::from_str_radix(&chunk, 16).unwrap_or(0));
        end = start;
    }

    while words.len() > 1 && words.last() == Some(&0) {
        words.pop();
    }

    words
}

/// Determine chunk size matching the portal JS `2 * biHighIndex(modulus)` rule.
fn chunk_size_from_modulus(modulus_hex: &str) -> Result<usize, LoginError> {
    let words = hex_words(modulus_hex);
    if words.len() <= 1 {
        return Err(LoginError::Encryption("RSA modulus 太短".to_string()));
    }
    let high_index = words.len() - 1;
    let chunk_size = 2 * high_index;
    if chunk_size == 0 {
        return Err(LoginError::Encryption("RSA modulus 无效".to_string()));
    }
    Ok(chunk_size)
}

/// Pack plaintext into 16-bit little-endian words like the portal JS.
fn encode_plaintext_block(chars: &[u8]) -> BigUint {
    let mut block = BigUint::from(0u32);
    let mut shift: u32 = 0;

    let mut index = 0;
    while index < chars.len() {
        let mut word = u64::from(chars[index]);
        if index + 1 < chars.len() {
            word |= u64::from(chars[index + 1]) << 8;
        }
        block += BigUint::from(word) << shift;
        shift += BI_RADIX_BITS;
        index += 2;
    }

    block
}

/// Format integers the same way the JS `BigInt` `biToHex` helper does.
fn int_to_portal_hex(value: &BigUint) -> String {
    if *value == BigUint::from(0u32) {
        return "0000".to_string();
    }

    let mut groups = Vec::new();
    let mut remaining = value.clone();
    let mask = BigUint::from(MAX_DIGIT_VAL);

    while remaining > BigUint::from(0u32) {
        let digit = (&remaining & &mask).to_u64_digits();
        let val = if digit.is_empty() { 0 } else { digit[0] };
        groups.push(format!("{val:04x}"));
        remaining >>= BI_RADIX_BITS;
    }

    groups.reverse();
    groups.join("")
}

/// Encrypt the password exactly as the captive portal expects.
///
/// # Errors
///
/// Returns `LoginError::Encryption` if the encryption fails due to invalid inputs.
pub fn encrypt_password(
    password: &str,
    public_key_exponent: &str,
    public_key_modulus: &str,
    mac_string: &str,
) -> Result<String, LoginError> {
    let password_mac = format!("{password}>{mac_string}");
    let password_encode: String = password_mac.chars().rev().collect();
    let chunk_size = chunk_size_from_modulus(public_key_modulus)?;

    let mut plaintext: Vec<u8> = password_encode.bytes().collect();
    while plaintext.len() % chunk_size != 0 {
        plaintext.push(0);
    }

    let exponent = BigUint::parse_bytes(public_key_exponent.as_bytes(), 16)
        .ok_or_else(|| LoginError::Encryption("无效的 exponent".to_string()))?;
    let modulus = BigUint::parse_bytes(public_key_modulus.as_bytes(), 16)
        .ok_or_else(|| LoginError::Encryption("无效的 modulus".to_string()))?;

    let mut encrypted_blocks = Vec::new();

    for offset in (0..plaintext.len()).step_by(chunk_size) {
        let end = (offset + chunk_size).min(plaintext.len());
        let block = encode_plaintext_block(&plaintext[offset..end]);
        let encrypted = block.modpow(&exponent, &modulus);
        encrypted_blocks.push(int_to_portal_hex(&encrypted));
    }

    Ok(encrypted_blocks.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod hex_words {
        use super::*;

        #[test]
        fn should_parse_hex_string_correctly() {
            let result = hex_words("abcd1234");
            assert_eq!(result, vec![0x1234, 0xabcd]);
        }

        #[test]
        fn should_handle_short_hex() {
            let result = hex_words("ab");
            assert_eq!(result, vec![0x00ab]);
        }
    }

    mod encrypt_password {
        use super::*;

        #[test]
        fn should_return_error_when_modulus_too_short() {
            let result = encrypt_password("test", "10001", "ab", "11:22:33");
            assert!(result.is_err(), "Expected error for short modulus");
        }

        #[test]
        fn should_return_error_when_exponent_invalid() {
            let result = encrypt_password("test", "zzzz", "abcd1234", "11:22:33");
            assert!(result.is_err(), "Expected error for invalid exponent");
        }

        #[test]
        fn should_encrypt_with_valid_inputs() {
            // 使用一个足够长的 modulus 进行测试
            let modulus = "a1b2c3d4e5f60718293a4b5c6d7e8f90";
            let exponent = "10001";
            let result = encrypt_password("password", exponent, modulus, "11:22:33");
            assert!(
                result.is_ok(),
                "Expected Ok, got: {:?}",
                result.unwrap_err()
            );
            let encrypted = result.unwrap();
            assert!(
                !encrypted.is_empty(),
                "Encrypted result should not be empty"
            );
        }
    }
}
