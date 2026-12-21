//! F8 puts the existing reader in a fixed-width pane. The window stays put.
use super::*;

use markdown_common::Divider;

pub(super) struct Split {
    shell: Container,
    pub(super) width: Signal<f32>,
}

impl Split {
    pub(super) fn mount(ui: &mut Ui, reader: Container) -> Self {
        let shell = ui.container(Absolute::default());
        fill(ui, shell.0, 0x343b41ff);
        ui.world.attach(shell.0, reader.0).unwrap();
        let divider = shell.child(ui, Stack::default());
        fill(ui, divider.0, 0x729995ff);
        let width = ui.world.signal(0.);
        for (entity, handle) in [(reader.0, false), (divider.0, true)] {
            ui.world
                .bind(
                    entity,
                    Attached::<AbsolutePlacement>::VALUE,
                    move |context| {
                        let pane = context.read(width)?;
                        Ok(AbsolutePlacement {
                            left: Some(if handle { pane } else { 0. }),
                            width: Some(if handle { Divider::THICKNESS } else { pane }),
                            top: Some(0.),
                            bottom: Some(0.),
                            ..Default::default()
                        })
                    },
                )
                .unwrap();
        }
        Self { shell, width }
    }

    pub(super) fn unmount(self, ui: &mut Ui, reader: Container) {
        ui.world.detach(reader.0).unwrap();
        ui.world
            .clear(reader.0, Attached::<AbsolutePlacement>::VALUE)
            .unwrap();
        ui.world.despawn(self.shell.0);
        ui.world.remove_signal(self.width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtl_divider_keeps_the_scroll_anchor_and_rebuilds_only_at_breakpoints() {
        let mut reader = Reader::new(crate::SAMPLE.to_owned());
        reader.set_language(
            LANGUAGES
                .iter()
                .position(|locale| locale.0 == "ar")
                .unwrap(),
        );
        reader.resize(Size {
            width: 1000.,
            height: 420.,
        });
        reader.toggle_split();
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let first = |reader: &Reader| {
            let list = reader.view.list();
            let key = list.semantics(|_| String::new()).items[0].key;
            (
                key,
                reader
                    .ui
                    .layout
                    .geometry(list.mounted(key).unwrap())
                    .unwrap()
                    .0
                    .y,
            )
        };
        let anchor = first(&reader);
        assert!(reader.divider.press(802.));
        let initial = reader.rebuilds;
        for (width, expected) in [
            (780., 0),
            (740., 0),
            (739., 1),
            (560., 1),
            (559., 2),
            (559., 2),
            (560., 3),
            (740., 4),
        ] {
            let previous = reader.size.width;
            assert!(reader.move_split(width + 2.));
            let (_, stats) = reader.frame_stats();
            assert_eq!(reader.rebuilds - initial, expected);
            assert_eq!(stats.arrangement_batches, usize::from(previous != width));
            assert_eq!(first(&reader), anchor);
            let bounds = reader.ui.accessible_bounds(reader.toggle.0).unwrap();
            assert!(bounds.x >= 0. && bounds.x + bounds.size.width <= width);
        }
    }
}
