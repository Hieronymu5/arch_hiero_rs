//! Standard Base64 (RFC 4648 §4) encoding and decoding.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encodes `bytes` as standard Base64 with `=` padding.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(char::from(ALPHABET[usize::from(b0 >> 2)]));
        out.push(char::from(
            ALPHABET[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))],
        ));
        if chunk.len() > 1 {
            out.push(char::from(
                ALPHABET[usize::from(((b1 & 0x0f) << 2) | (b2 >> 6))],
            ));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(ALPHABET[usize::from(b2 & 0x3f)]));
        } else {
            out.push('=');
        }
    }
    out
}

fn value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes standard Base64 with `=` padding.
pub fn decode(input: &str) -> Result<Vec<u8>, &'static str> {
    let bytes = input.as_bytes();
    let (chunks, remainder) = bytes.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err("invalid base64 length");
    }
    let mut out = Vec::with_capacity(chunks.len() * 3);
    let last = chunks.len().saturating_sub(1);
    for (index, &[c0, c1, c2, c3]) in chunks.iter().enumerate() {
        let is_last = index == last;
        let v0 = value(c0).ok_or("invalid base64 character")?;
        let v1 = value(c1).ok_or("invalid base64 character")?;
        match (c2, c3) {
            (b'=', b'=') if is_last => {
                if v1 & 0x0f != 0 {
                    return Err("non-zero trailing base64 bits");
                }
                out.push((v0 << 2) | (v1 >> 4));
            }
            (c2, b'=') if is_last => {
                let v2 = value(c2).ok_or("invalid base64 character")?;
                if v2 & 0x03 != 0 {
                    return Err("non-zero trailing base64 bits");
                }
                out.push((v0 << 2) | (v1 >> 4));
                out.push((v1 << 4) | (v2 >> 2));
            }
            (c2, c3) => {
                let v2 = value(c2).ok_or("invalid base64 character")?;
                let v3 = value(c3).ok_or("invalid base64 character")?;
                out.push((v0 << 2) | (v1 >> 4));
                out.push((v1 << 4) | (v2 >> 2));
                out.push((v2 << 6) | v3);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_4648_vectors() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(plain.as_bytes()), encoded);
            assert_eq!(decode(encoded).unwrap(), plain.as_bytes());
        }
    }

    #[test]
    fn round_trips_all_byte_values_and_lengths() {
        let bytes: Vec<u8> = (0..=255).collect();
        for len in 0..=64 {
            let slice = &bytes[..len];
            assert_eq!(decode(&encode(slice)).unwrap(), slice);
        }
        assert_eq!(decode(&encode(&bytes)).unwrap(), bytes);
    }

    #[test]
    fn rejects_invalid_inputs() {
        for bad in [
            "a", "ab", "abc", "====", "Zm=v", "Zg==Zg==", "Zh==", "Zm9=", "Zm9!",
        ] {
            assert!(decode(bad).is_err(), "{bad} should fail");
        }
    }
}
