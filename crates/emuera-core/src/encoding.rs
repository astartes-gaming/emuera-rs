use crate::config::UseLanguage;
use crate::error::EmueraError;
use encoding_rs::{BIG5, EUC_KR, Encoding, GBK, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE};
use std::path::Path;

/// Map `UseLanguage` to the default legacy encoding matching `LangManager.setEncode`.
pub fn default_encoding(lang: UseLanguage) -> &'static Encoding {
    match lang {
        UseLanguage::Japanese => SHIFT_JIS,
        UseLanguage::Korean => EUC_KR,
        UseLanguage::ChineseHans => GBK,
        UseLanguage::ChineseHant => BIG5,
    }
}

/// Decode file bytes using BOM detection (UTF-8, UTF-16LE/BE) with fallback to `default_lang`.
/// Mirrors .NET `StreamReader(stream, Config.Encode)` with `detectEncodingFromByteOrderMarks = true`.
pub fn decode_era_bytes(bytes: &[u8], default_lang: UseLanguage) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let (cow, _) = UTF_8.decode_without_bom_handling(rest);
        return cow.into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (cow, _) = UTF_16LE.decode_without_bom_handling(rest);
        return cow.into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (cow, _) = UTF_16BE.decode_without_bom_handling(rest);
        return cow.into_owned();
    }
    let enc = default_encoding(default_lang);
    let (cow, _) = enc.decode_without_bom_handling(bytes);
    cow.into_owned()
}

/// Encode text into UTF-8 (without BOM) or the configured East Asian codepage.
pub fn encode_era_str(text: &str, use_utf8: bool, lang: UseLanguage) -> Vec<u8> {
    if use_utf8 {
        return text.as_bytes().to_vec();
    }
    let enc = default_encoding(lang);
    let (cow, _, _) = enc.encode(text);
    cow.into_owned()
}

/// Read an Era text file from disk and decode it.
pub fn read_era_file(path: &Path, default_lang: UseLanguage) -> Result<String, EmueraError> {
    let bytes = std::fs::read(path)?;
    Ok(decode_era_bytes(&bytes, default_lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_shift_jis_without_bom() {
        let (encoded, _, _) = SHIFT_JIS.encode("テスト文字列");
        assert_eq!(
            decode_era_bytes(&encoded, UseLanguage::Japanese),
            "テスト文字列"
        );
    }

    #[test]
    fn decode_utf8_with_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("UTF8テスト♥".as_bytes());
        assert_eq!(decode_era_bytes(&bytes, UseLanguage::Japanese), "UTF8テスト♥");
    }

    #[test]
    fn decode_utf16le_with_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "UTF16テスト".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_era_bytes(&bytes, UseLanguage::Japanese), "UTF16テスト");
    }

    #[test]
    fn encode_roundtrip_sjis_and_utf8() {
        let text = "日本語テキスト123";
        let sjis = encode_era_str(text, false, UseLanguage::Japanese);
        assert_eq!(decode_era_bytes(&sjis, UseLanguage::Japanese), text);

        let utf8 = encode_era_str(text, true, UseLanguage::Japanese);
        assert_eq!(std::str::from_utf8(&utf8).unwrap(), text);
    }
}
