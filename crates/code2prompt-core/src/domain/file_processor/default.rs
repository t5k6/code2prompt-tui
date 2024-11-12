//! Default text processor: encoding-aware decoding of raw bytes to text.

use std::path::Path;

use super::FileProcessor;

/// Decodes raw file bytes to a UTF-8 string.
///
/// Fast path: valid UTF-8 is validated zero-copy and borrowed (with a
/// leading U+FEFF BOM stripped if present). Slow path: BOM sniffing first
/// (`Encoding::for_bom` is exact for UTF-16/32, where `chardetng` cannot
/// reliably guess from a short sample), otherwise `chardetng` guesses the
/// encoding and `encoding_rs` transcodes it — so text files in
/// UTF-16/Latin-1/Shift-JIS/etc. are included instead of being dropped.
/// Binary detection stays with the caller (`content_inspector` in the
/// traversal), so this only ever sees plausibly-textual content.
pub fn decode_text_bytes(content: &[u8]) -> String {
    match std::str::from_utf8(content) {
        Ok(s) => s.strip_prefix('\u{feff}').unwrap_or(s).to_string(),
        Err(_) => {
            let (encoding, bom_len) = match encoding_rs::Encoding::for_bom(content) {
                Some((enc, len)) => (enc, len),
                None => {
                    let mut detector =
                        chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
                    detector.feed(content, true);
                    (detector.guess(None, chardetng::Utf8Detection::Allow), 0)
                }
            };
            let (cow, _used, _had_errors) = encoding.decode(&content[bom_len..]);
            cow.into_owned()
        }
    }
}

/// The default processor used for every file without a specialised one.
pub struct DefaultTextProcessor;

impl FileProcessor for DefaultTextProcessor {
    fn process(&self, content: &[u8], _path: &Path) -> String {
        decode_text_bytes(content)
    }
}

#[cfg(test)]
mod tests {
    use super::decode_text_bytes;

    #[test]
    fn utf8_fast_path_strips_bom() {
        assert_eq!(decode_text_bytes(b"\xef\xbb\xbfhello"), "hello");
    }

    #[test]
    fn utf8_without_bom_is_unchanged() {
        assert_eq!(decode_text_bytes(b"plain text"), "plain text");
    }

    #[test]
    fn latin1_is_transcoded_not_dropped() {
        // "café" in ISO-8859-1: 0xE9 is not valid UTF-8 on its own.
        assert_eq!(decode_text_bytes(b"caf\xe9"), "caf\u{e9}");
    }

    #[test]
    fn utf16le_with_bom_is_transcoded_and_stripped() {
        // "hi" in UTF-16LE with BOM.
        let bytes = [0xFF, 0xFE, b'h', 0x00, b'i', 0x00];
        assert_eq!(decode_text_bytes(&bytes), "hi");
    }
}
