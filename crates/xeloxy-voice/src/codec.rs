//! Hand written byte codecs.
//!
//! The workspace manifest is fixed, so there is no `base64` crate available.
//! These helpers implement standard base64 (RFC 4648, with padding) and hex
//! decoding locally.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode bytes as standard base64 with padding.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let packed = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(packed >> 18) as usize & 0x3f] as char);
        out.push(ALPHABET[(packed >> 12) as usize & 0x3f] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(packed >> 6) as usize & 0x3f] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[packed as usize & 0x3f] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Build a `multipart/form-data` body with simple text fields.
///
/// The body is terminated with the closing boundary, so it can be sent as the
/// request body directly.
pub fn multipart_fields(boundary: &str, fields: &[(&str, &str)]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

/// A unique multipart boundary.
pub fn multipart_boundary() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("xeloxy-{:x}-{:x}", std::process::id(), count)
}

/// Decoded PCM from a RIFF/WAVE file.
#[derive(Debug, Clone, PartialEq)]
pub struct WavData {
    /// Samples per second.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
    /// Mono samples, 16 bit signed.
    pub samples: Vec<i16>,
}

/// Read a canonical RIFF/WAVE file with 16 bit PCM.
///
/// Only the chunks that matter are parsed: `fmt ` for the format and `data`
/// for the samples. Stereo is downmixed to mono by averaging the channels.
pub fn wav_read(bytes: &[u8]) -> Option<WavData> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut offset = 12usize;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut data: Option<&[u8]> = None;

    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let start = offset + 8;
        let end = start.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        if id == b"fmt " {
            if size < 16 {
                return None;
            }
            channels = u16::from_le_bytes(bytes[start + 2..start + 4].try_into().ok()?);
            sample_rate = u32::from_le_bytes(bytes[start + 4..start + 8].try_into().ok()?);
            bits = u16::from_le_bytes(bytes[start + 14..start + 16].try_into().ok()?);
        } else if id == b"data" {
            data = Some(&bytes[start..end]);
        }
        // Chunks are padded to an even length.
        offset = end + (size % 2);
    }

    if bits != 16 || channels == 0 || sample_rate == 0 {
        return None;
    }
    let raw = data?;
    let mut samples = Vec::with_capacity(raw.len() / 2);
    for pair in raw.as_chunks::<2>().0 {
        samples.push(i16::from_le_bytes(*pair));
    }
    if channels > 1 {
        let frames = samples.len() / channels as usize;
        samples = samples
            .chunks(channels as usize)
            .take(frames)
            .map(|frame| {
                let sum: i32 = frame.iter().map(|sample| *sample as i32).sum();
                (sum / frame.len() as i32) as i16
            })
            .collect();
    }
    Some(WavData {
        sample_rate,
        channels,
        samples,
    })
}

/// Wrap mono 16 bit PCM in a canonical 44 byte RIFF/WAVE container.
pub fn wav_bytes(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = pcm.len() as u32;
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

/// Decode standard base64, ignoring embedded whitespace.
///
/// Returns `None` for any character outside the alphabet or for a length that
/// cannot describe whole bytes.
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() / 4 * 3);
    let mut accumulator: u32 = 0;
    let mut bits: u32 = 0;
    let mut padding = 0usize;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            // Data after padding is malformed.
            return None;
        }
        let value = base64_value(byte)?;
        accumulator = (accumulator << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    if padding > 2 {
        return None;
    }
    Some(out)
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decode a lowercase or uppercase hex string into bytes.
pub fn hex_decode(input: &str) -> Option<Vec<u8>> {
    let trimmed = input.trim();
    if !trimmed.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let high = hex_value(bytes[i])?;
        let low = hex_value(bytes[i + 1])?;
        out.push((high << 4) | low);
        i += 2;
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode(b"h"), "aA==");
        assert_eq!(base64_encode(b"he"), "aGU=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(
            base64_encode(b"The quick brown fox jumps over the lazy dog"),
            "VGhlIHF1aWNrIGJyb3duIGZveCBqdW1wcyBvdmVyIHRoZSBsYXp5IGRvZw=="
        );
    }

    #[test]
    fn base64_round_trips_binary_payloads() {
        let payload: Vec<u8> = (0..=255u8).collect();
        let encoded = base64_encode(&payload);
        assert!(encoded.len().is_multiple_of(4));
        assert!(encoded.ends_with("=="));
        // Spot check the first group: 0x00 0x01 0x02 -> "AAEC".
        assert!(encoded.starts_with("AAEC"));
    }

    #[test]
    fn base64_decode_reverses_encode() {
        for payload in [
            Vec::new(),
            b"h".to_vec(),
            b"he".to_vec(),
            b"hello".to_vec(),
            b"foobar".to_vec(),
            (0..=255u8).collect(),
        ] {
            let encoded = base64_encode(&payload);
            assert_eq!(base64_decode(&encoded), Some(payload));
        }
        // Embedded whitespace is tolerated; bad input is refused.
        assert_eq!(base64_decode("aGVs\nbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64_decode("!!!!"), None);
        assert_eq!(base64_decode("aGVsbG8"), Some(b"hello".to_vec()));
    }

    #[test]
    fn hex_decode_parses_pairs_and_rejects_bad_input() {
        assert_eq!(hex_decode("deadBEEF"), Some(vec![0xde, 0xad, 0xbe, 0xef]));
        assert_eq!(hex_decode(""), Some(Vec::new()));
        assert_eq!(hex_decode("abc"), None);
        assert_eq!(hex_decode("zz"), None);
    }

    #[test]
    fn wav_header_is_canonical() {
        let pcm = vec![0u8; 320];
        let wav = wav_bytes(&pcm, 16_000);
        assert_eq!(wav.len(), 44 + pcm.len());
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 356);
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 32_000);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 320);
    }

    #[test]
    fn wav_read_reverses_wav_bytes() {
        let pcm: Vec<u8> = (0..64u16)
            .flat_map(|value| (value as i16).to_le_bytes())
            .collect();
        let wav = wav_bytes(&pcm, 24_000);
        let decoded = wav_read(&wav).expect("wav must decode");
        assert_eq!(decoded.sample_rate, 24_000);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.samples.len(), 64);
        assert_eq!(decoded.samples[0], 0);
        assert_eq!(decoded.samples[63], 63);
    }

    #[test]
    fn wav_read_downmixes_stereo_and_rejects_junk() {
        // Two frames of stereo: (100, 200) and (300, 400).
        let pcm: Vec<u8> = [100i16, 200, 300, 400]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        let mut wav = wav_bytes(&pcm, 16_000);
        wav[22..24].copy_from_slice(&2u16.to_le_bytes()); // channels
        wav[32..34].copy_from_slice(&4u16.to_le_bytes()); // block align
        let decoded = wav_read(&wav).expect("stereo wav must decode");
        assert_eq!(decoded.channels, 2);
        assert_eq!(decoded.samples, vec![150, 350]);

        assert!(wav_read(b"not a wav file").is_none());
        assert!(wav_read(&[]).is_none());
    }
}
