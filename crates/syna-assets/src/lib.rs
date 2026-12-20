//! Window-local resources. Handles are valid only in the originating UI.
//! Consumers and retained scenes share immutable bytes across replacements.
#![no_std]
extern crate alloc;
use alloc::{collections::BTreeMap, string::String, sync::Arc, vec::Vec};
use syna_core::{Bitmap, Entity, Layout, PaintStyle, PropertyError, Signal, World};
use syna_text::Text;

#[derive(Default)]
pub struct Assets {
    images: BTreeMap<String, Image>,
    pub fonts: Fonts,
}
#[derive(Clone, Copy)]
pub struct Image(Signal<(u64, Bitmap)>);
impl Assets {
    /// Register the default once. Later mounts with the same name see the live version.
    pub fn image(&mut self, world: &mut World, name: &str, bitmap: Bitmap) -> Image {
        *self.images.entry(name.into()).or_insert_with(|| {
            assert!(
                (PaintStyle::BITMAP.validate)(&bitmap),
                "invalid initial bitmap"
            );
            Image(world.signal((1, bitmap)))
        })
    }
}
impl Image {
    pub fn revision(self, world: &World) -> u64 {
        world.signal_value(self.0).expect("image owner").0
    }
    pub fn bitmap(self, world: &World) -> &Bitmap {
        &world.signal_value(self.0).expect("image owner").1
    }
    pub fn bind(self, world: &mut World, entity: Entity) -> Result<(), PropertyError> {
        world.bind(entity, PaintStyle::BITMAP, move |context| {
            Ok(context.read(self.0)?.1)
        })
    }
    pub fn replace(self, world: &mut World, bitmap: Bitmap) -> Result<u64, &'static str> {
        if !(PaintStyle::BITMAP.validate)(&bitmap) {
            return Err("invalid bitmap");
        }
        let revision = self.revision(world);
        if self.bitmap(world) == &bitmap {
            return Ok(revision);
        }
        world
            .set_signal(self.0, (revision + 1, bitmap))
            .map_err(|_| "missing image")?;
        Ok(revision + 1)
    }
}

/// A slot in an ordered fallback stack. The scene uses the same slot across revisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font(usize);
#[derive(Default, Clone)]
pub struct Fonts {
    faces: Vec<Face>,
    installed: Option<(u64, usize, f32)>,
}
#[derive(Clone)]
struct Face {
    name: String,
    bytes: Arc<[u8]>,
    revision: u64,
}
pub struct PreparedFonts {
    stack: Fonts,
    budget: usize,
    text: Text,
}
impl Fonts {
    pub fn register(&mut self, name: &str, bytes: Arc<[u8]>) -> Font {
        if let Some(font) = self.get(name) {
            return font;
        }
        let font = Font(self.faces.len());
        self.installed = None;
        self.faces.push(Face {
            name: name.into(),
            bytes,
            revision: 1,
        });
        font
    }
    pub fn get(&self, name: &str) -> Option<Font> {
        self.faces
            .iter()
            .position(|face| face.name == name)
            .map(Font)
    }
    pub fn revision(&self, font: Font) -> u64 {
        self.faces[font.0].revision
    }
    /// Stage the entire stack so invalid faces never reach live shaping or layout.
    pub fn prepare(
        &self,
        replacements: impl IntoIterator<Item = (Font, Arc<[u8]>)>,
        budget: usize,
    ) -> Result<PreparedFonts, &'static str> {
        let mut stack = self.clone();
        for (font, bytes) in replacements {
            stack.faces.get_mut(font.0).ok_or("unknown font")?.bytes = bytes;
        }
        let text = Text::new(stack.faces.iter().map(|face| face.bytes.clone()), budget)?;
        Ok(PreparedFonts {
            stack,
            text,
            budget,
        })
    }
    pub fn install(
        &mut self,
        layout: &mut Layout,
        mut prepared: PreparedFonts,
        scale: f32,
    ) -> bool {
        assert!(
            self.faces.iter().map(|face| &face.name).eq(prepared
                .stack
                .faces
                .iter()
                .map(|face| &face.name)),
            "font stack changed during preparation"
        );
        let mut changed = false;
        for (current, next) in self.faces.iter().zip(&mut prepared.stack.faces) {
            let replaced = current.bytes != next.bytes;
            next.revision = current.revision + u64::from(replaced);
            changed |= replaced;
        }
        if !changed && self.installed == Some((layout.font_revision(), prepared.budget, scale)) {
            return false;
        }
        layout.set_text(prepared.text, scale);
        *self = prepared.stack;
        self.installed = Some((layout.font_revision(), prepared.budget, scale));
        true
    }
}

#[test]
fn duplicate_names_reuse_the_handle_and_invalid_replacements_preserve_bytes() {
    let mut world = World::new();
    let mut assets = Assets::default();
    let initial = Bitmap {
        width: 1,
        height: 1,
        pixels: [1, 2, 3, 255].into(),
    };
    let image = assets.image(&mut world, "logo", initial.clone());
    let other = Bitmap {
        pixels: [4, 5, 6, 255].into(),
        ..initial.clone()
    };
    let alias = assets.image(&mut world, "logo", other.clone());
    assert_eq!(alias.bitmap(&world), &initial);
    assert_eq!(image.replace(&mut world, other.clone()), Ok(2));
    assert_eq!(alias.replace(&mut world, other.clone()), Ok(2));
    assert!(
        image
            .replace(
                &mut world,
                Bitmap {
                    width: 2,
                    ..initial
                }
            )
            .is_err()
    );
    assert_eq!(alias.revision(&world), 2);
    assert_eq!(image.bitmap(&world), &other);
}
