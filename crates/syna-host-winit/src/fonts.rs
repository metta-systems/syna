use {
    fontique::{Collection, GenericFamily},
    std::{collections::HashSet, sync::Arc},
};

/// Append the first usable face for each named or generic family, in order.
///
/// Call once when building a desktop font stack. Reuse the resulting shared
/// bytes across layout and measurement engines. Unknown families, collections
/// and invalid faces are skipped. Existing entries keep their priority.
/// The byte budget applies only to newly appended fonts.
pub fn extend_system_fonts(stack: &mut Vec<Arc<[u8]>>, families: &[&str], mut budget: usize) {
    let mut system = Collection::default();
    let mut seen = HashSet::new();
    for name in families {
        let ids: Vec<_> = match GenericFamily::parse(name) {
            Some(generic) => system.generic_families(generic).collect(),
            None => system.family_id(name).into_iter().collect(),
        };
        for id in ids {
            let Some(family) = system.family(id) else {
                continue;
            };
            let Some(face) = family.default_font() else {
                continue;
            };
            if face.index() != 0 {
                continue;
            }
            if seen.contains(&face.source().id()) {
                break;
            }
            let Some(blob) = face.load(None) else {
                continue;
            };
            let bytes = blob.data();
            if bytes.len() > budget
                || ttf_parser::fonts_in_collection(bytes).is_some()
                || ttf_parser::Face::parse(bytes, 0).is_err()
            {
                continue;
            }
            seen.insert(face.source().id());
            if !stack.iter().any(|existing| existing.as_ref() == bytes) {
                budget -= bytes.len();
                stack.push(bytes.into());
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_families_do_not_displace_explicit_fonts() {
        let first = Arc::<[u8]>::from([1, 2, 3]);
        let mut stack = vec![first.clone()];
        extend_system_fonts(&mut stack, &["Syna missing fixture face", "emoji"], 0);
        assert_eq!(stack.len(), 1);
        assert!(Arc::ptr_eq(&stack[0], &first));
    }

    #[test]
    #[ignore = "requires Ubuntu fonts-noto-color-emoji"]
    fn ubuntu_color_face_is_discovered_once() {
        let mut stack = vec![];
        extend_system_fonts(
            &mut stack,
            &["Noto Color Emoji", "Noto Color Emoji"],
            24 * 1024 * 1024,
        );
        assert_eq!(stack.len(), 1);
        let face = ttf_parser::Face::parse(&stack[0], 0).unwrap();
        assert!(
            face.glyph_raster_image(face.glyph_index('🦀').unwrap(), 16)
                .is_some()
        );
    }
}
