//! GNU MO revision 0. Unmarked UTF-8 messages are literal translations.
//! Marked messages contain full Fluent entries, including terms and attributes.
use {
    crate::{Catalog, Mapping},
    core::fmt::Write,
};

impl Catalog {
    pub fn from_mo(locale: &str, bytes: &[u8], keys: &[Mapping<'_>]) -> Result<Self, String> {
        let Some(magic) = bytes.get(..4) else {
            return Err("missing MO header".into());
        };
        let decode = match magic {
            [0xde, 0x12, 0x04, 0x95] => u32::from_le_bytes,
            [0x95, 0x04, 0x12, 0xde] => u32::from_be_bytes,
            _ => return Err("invalid MO magic".into()),
        };
        let word = |input: &[u8]| decode(input[..4].try_into().unwrap()) as usize;
        if bytes.len() < 28 || word(&bytes[4..]) != 0 {
            return Err("expected MO revision 0".into());
        }
        let count = word(&bytes[8..]);
        let length = count.checked_mul(8).ok_or("MO table overflow")?;
        let descriptors = |offset: usize| {
            bytes
                .get(offset..)
                .and_then(|tail| tail.get(..length))
                .ok_or("truncated MO table")
        };
        let strings = |descriptor: &[u8]| {
            let size = word(descriptor);
            let start = word(&descriptor[4..]);
            let data = bytes
                .get(start..)
                .filter(|tail| tail.get(size) == Some(&0))
                .ok_or("invalid MO string")?;
            core::str::from_utf8(&data[..size]).map_err(|_| "expected UTF-8 MO")
        };
        let originals = descriptors(word(&bytes[12..]))?;
        let translations = descriptors(word(&bytes[16..]))?;
        let mut resource = String::new();
        for (original, translation) in originals
            .as_chunks::<8>()
            .0
            .iter()
            .zip(translations.as_chunks::<8>().0)
        {
            let original = strings(original)?;
            let translation = strings(translation)?;
            if original.is_empty() || translation.is_empty() {
                continue;
            }
            if original.contains('\0') || translation.contains('\0') {
                return Err("encode plural selectors as Fluent entries".into());
            }
            let (context, source) = original
                .split_once('\x04')
                .map_or((None, original), |(tag, text)| (Some(tag), text));
            if context == Some("syna:fluent") {
                resource.push_str(translation);
                resource.push('\n');
            } else if let Some((_, _, id)) = keys
                .iter()
                .find(|(text, tag, _)| *text == source && *tag == context)
            {
                // Plain PO data must never become executable Fluent expressions.
                let escaped = translation
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\u000A")
                    .replace('\r', "\\u000D");
                writeln!(resource, "{id} = {{ \"{escaped}\" }}").unwrap();
            }
        }
        Self::new(locale, &resource, keys)
    }
}
