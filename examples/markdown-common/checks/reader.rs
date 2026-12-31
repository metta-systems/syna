#[cfg(test)]
mod tests {
    use {super::*, crate::SAMPLE};

    fn size(width: f32) -> Size {
        Size {
            width,
            height: 420.,
        }
    }

    fn status_catalogs(
        locale: &str,
        entries: &[(&str, &str)],
        bytes: &[u8],
    ) -> [Arc<syna::l10n::Catalog>; 3] {
        use syna::l10n::{Catalog, Table};
        let keys = markdown_common::KEYS;
        let (_, ftl) = LANGUAGES
            .iter()
            .find(|(language, _)| *language == locale)
            .unwrap();
        [
            Catalog::new(locale, ftl, keys).unwrap().into(),
            Catalog::from_table(locale, Table { keys, entries })
                .unwrap()
                .into(),
            Catalog::from_mo(locale, bytes, keys).unwrap().into(),
        ]
    }

    fn assert_status(reader: &mut Reader, expected: &str) {
        reader.frame();
        let visible = reader
            .ui
            .world
            .children(reader.status.0)
            .find(|&entity| reader.ui.semantics(entity).unwrap().name == expected)
            .unwrap_or_else(|| {
                panic!(
                    "missing {expected:?} in {:?}",
                    reader
                        .ui
                        .world
                        .children(reader.status.0)
                        .map(|entity| reader.ui.semantics(entity).unwrap().name.clone())
                        .collect::<Vec<_>>()
                )
            });
        let label = reader.ui.layout.label(visible).unwrap();
        assert_eq!(label.paragraph.as_ref().unwrap().missing, 0);
        assert!(label.bounds.size.width > 0. && label.bounds.size.height > 0.);
        let tree = reader.tree(1.);
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, node)| node.value() == Some(expected))
                .count(),
            1,
            "{expected:?}"
        );
    }

    #[test]
    fn divider_resizes_only_the_reader_and_retains_editors() {
        let mut reader = Reader::new(crate::SAMPLE.to_owned());
        let window = Size {
            width: 1000.,
            height: 760.,
        };
        reader.resize(window);
        reader.frame();
        let document = reader.view.root();
        reader.toggle();
        reader.frame();
        reader.preedit("日本".into(), Some((3, 3)));
        reader.frame();
        let selection = reader.view.selection();
        let focus = reader.ui.input().focus();
        reader.toggle_split();
        reader.frame();
        for find in [false, true] {
            if find {
                reader.commit_ime("日本");
                reader.key(
                    &syna::host::Key::Character("f".into()),
                    None,
                    syna::host::Modifiers {
                        control: true,
                        ..Default::default()
                    },
                    false,
                );
                reader.frame();
            }
            let field = reader.ui.input().focus();
            assert!(reader.divider.press(reader.size.width + 2.));
            for width in [740., 739., 560., 559., 560., 740., 800.] {
                assert!(reader.move_split(width + 2.));
                reader.frame();
                assert_eq!(reader.window, window);
                assert_eq!(
                    reader
                        .ui
                        .layout
                        .allocated_slot(document)
                        .unwrap()
                        .size
                        .width,
                    width - reader.side
                );
                assert_eq!(reader.view.root(), document);
                assert_eq!(reader.side > 0., width >= 740.);
                assert_eq!(reader.footer(), if width < 560. { 110. } else { 64. });
                assert_eq!(reader.ui.input().focus(), field);
                if find {
                    assert!(reader.find_focused());
                    let bounds = reader.ui.accessible_bounds(field.unwrap()).unwrap();
                    assert!(bounds.x + bounds.size.width <= width);
                } else {
                    assert_eq!(reader.ui.input().focus(), focus);
                    assert!(reader.view.composing());
                    assert_eq!(reader.view.selection(), selection);
                }
                let (_, stats) = reader.frame_stats();
                assert_eq!(stats.arrangement_batches, 0);
            }
            reader.stop_drag();
        }
        reader.toggle_split();
        reader.frame();
        assert_eq!(reader.size, window);
        assert!(reader.find_focused());
    }

    #[test]
    fn arabic_catalog_alone_selects_six_word_forms_in_the_footer() {
        for catalog in status_catalogs(
            "ar",
            include!("catalogs/ar.rs"),
            include_bytes!("catalogs/ar.mo"),
        ) {
            let mut reader = Reader::new(String::new());
            reader.resize(size(340.));
            reader.catalogs[3] = Some(catalog);
            reader.set_language(3);
            for (count, expected) in [
                (0, "لا توجد كلمات"),
                (1, "كلمة واحدة"),
                (2, "كلمتان"),
                (3, "\u{2068}3\u{2069} كلمات"),
                (11, "\u{2068}11\u{2069} كلمةً"),
                (100, "\u{2068}100\u{2069} كلمة"),
            ] {
                reader.view.replace(&mut reader.ui, "كلمة ".repeat(count));
                assert_status(&mut reader, expected);
            }
        }
    }

    #[test]
    fn hebrew_verb_agrees_with_the_same_author_in_each_catalog() {
        for catalog in status_catalogs(
            "he",
            include!("catalogs/he.rs"),
            include_bytes!("catalogs/he.mo"),
        ) {
            for (gender, wording) in [("female", "ערכה לאחרונה"), ("male", "ערך לאחרונה")]
            {
                let mut reader = Reader::with_gender("One".into(), gender);
                reader.resize(size(960.));
                reader.catalogs[4] = Some(catalog.clone());
                assert_status(&mut reader, "Last edited by \u{2068}Alex\u{2069}");
                reader.set_language(4);
                assert_status(&mut reader, &format!("\u{2068}Alex\u{2069} {wording}"));
                reader.switch_language();
                assert_status(&mut reader, "\u{2068}1\u{2069} word");
            }
        }
    }

    #[test]
    fn presentation_controls_hit_testing_and_accessibility_during_reversal() {
        let mut reader = Reader::new(SAMPLE.into());
        let ms = Duration::from_millis;
        reader.resize(size(960.));
        reader.frame_at(ms(0), false);
        reader.watch_controls();
        reader.presentation.publish(reader.extractor.scene());
        let initial = reader.displayed(reader.toggle.0).unwrap();
        reader.toggle();
        reader.frame_at(ms(10), false);
        let id = reader
            .extractor
            .id(reader.toggle.0, VisualRole::Group)
            .unwrap();
        let target = reader.extractor.scene().visible_bounds(id).unwrap();
        assert_eq!(initial.y - target.y, 9.);
        let bottom = [initial.x + 1., initial.y + initial.size.height - 1.];
        assert!(reader.hit(reader.toggle.0, bottom));
        let (sample, _) = reader.extractor.scene().sample(ms(70)).unwrap();
        reader.presentation.publish(&sample);
        let shown = reader.displayed(reader.toggle.0).unwrap();
        assert!(target.y < shown.y && shown.y < initial.y);
        assert!(!reader.hit(reader.toggle.0, bottom));
        let tree = reader.tree(1.5);
        let (_, button) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("View document"))
            .unwrap();
        assert_eq!(button.bounds(), Some(syna::accesskit::screen(shown, 1.5)));
        reader.click([shown.x + 1., shown.y + 1.]);
        assert!(!reader.view.editing());
        reader.frame_at(ms(70), false);
        let (reverse, _) = reader.extractor.scene().sample(ms(70)).unwrap();
        assert_eq!(reverse.visible_bounds(id), Some(shown));
        assert!(reader.extractor.scene().sample(ms(130)).is_none());
        assert_eq!(reader.extractor.scene().visible_bounds(id), Some(initial));
    }

    #[test]
    fn reduced_motion_and_outline_recycling_stop_visual_tracks() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame_at(Duration::ZERO, false);
        reader.section(true);
        reader.frame_at(Duration::ZERO, false);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(10))
                .is_some()
        );
        reader.resize(size(480.));
        reader.frame_at(Duration::from_millis(15), false);
        assert!(reader.extractor.scene().motions().next().is_none());
        reader.toggle();
        reader.frame_at(Duration::from_millis(20), false);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(40))
                .is_some()
        );
        reader.frame_at(Duration::from_millis(40), true);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(41))
                .is_none()
        );
        assert!(
            reader
                .frame_at(Duration::from_millis(50), false)
                .0
                .is_none()
        );
    }

    fn first(reader: &Reader) -> (u64, f32) {
        let item = reader
            .view
            .list()
            .semantics(|_| String::new())
            .items
            .remove(0);
        let row = reader.view.list().mounted(item.key).unwrap();
        (item.key, reader.ui.layout.geometry(row).unwrap().0.y)
    }

    #[cfg(feature = "reload")]
    #[test]
    fn font_reload_preserves_anchor_selection_and_fresh_pixels() {
        use syna::host::{
            Application,
            reload::{Outcome, Patches, Snapshot},
        };
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        let mut dev = reader.development().unwrap();
        let font = reader.ui.assets.fonts.get("regular").unwrap();
        let snapshot = |revision, bytes: Result<Vec<u8>, String>| {
            let mut snapshot = Snapshot::read(revision, dev.paths());
            snapshot.files.last_mut().unwrap().1 = bytes;
            snapshot
        };
        let missing = snapshot(1, Err("missing".into()));
        let broken = snapshot(2, Ok(vec![0, 255]));
        let replacement = snapshot(3, Ok(dejavu::serif::regular().to_vec()));
        let unchanged = snapshot(4, Ok(dejavu::serif::regular().to_vec()));
        let restore = snapshot(5, Ok(dejavu::sans::regular().to_vec()));
        for invalid in [missing, broken] {
            assert!(dev.apply_snapshot(&mut reader, invalid));
            reader.frame();
            assert_eq!(
                reader
                    .ui
                    .world
                    .resolve(reader.root.0, Patches::LATEST)
                    .unwrap()
                    .value
                    .outcome,
                Outcome::Rejected
            );
            assert_eq!(reader.ui.assets.fonts.revision(font), 1);
        }
        dev.apply_snapshot(&mut reader, replacement.clone());
        let (transaction, stats) = reader.frame_stats();
        assert_eq!(reader.ui.assets.fonts.revision(font), 2);
        assert!(stats.measured > 0);
        let ops = transaction.unwrap().ops;
        assert_eq!(
            ops.iter()
                .filter(|op| matches!(op, syna::scene::Op::Load(1, _)))
                .count(),
            1
        );
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(SAMPLE.into());
        fresh
            .development()
            .unwrap()
            .apply_snapshot(&mut fresh, replacement);
        fresh.resize(size(960.));
        fresh.frame();
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        for scale in [1., 1.5] {
            let pixels = |app: &Reader| {
                syna::render::cpu_frame_scaled(
                    app.extractor.scene(),
                    (960. * scale) as u16,
                    (420. * scale) as u16,
                    scale,
                )
            };
            assert!(pixels(&reader).data_as_u8_slice() == pixels(&fresh).data_as_u8_slice());
        }
        let revision = reader.ui.layout.font_revision();
        dev.apply_snapshot(&mut reader, unchanged);
        reader.frame();
        assert_eq!(reader.ui.layout.font_revision(), revision);
        reader.toggle();
        reader.frame();
        reader.edit(Command::Custom(Edit::Insert("draft".into())));
        reader.frame();
        let selection = reader.view.selection();
        let draft = reader.view.source().to_string();
        dev.apply_snapshot(&mut reader, restore);
        reader.frame();
        assert_eq!(reader.ui.assets.fonts.revision(font), 3);
        assert_eq!(reader.view.selection(), selection);
        assert_eq!(reader.view.source().to_string(), draft);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), SAMPLE);
    }

    #[cfg(all(feature = "reload", feature = "desktop"))]
    #[test]
    #[ignore = "requires a GPU"]
    fn repeated_font_reloads_match_full_gpu_draws() {
        use syna::{
            host::{Application, reload::Snapshot},
            scene::{Op, Scene},
            wgpu::Gpu,
        };
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        let mut dev = reader.development().unwrap();
        let mut scene = Scene::default();
        let mut gpu = Gpu::offscreen(960, 420).unwrap();
        let mut references: [Option<Vec<u8>>; 2] = [None, None];
        for step in 0..=16 {
            let variant = step % 2;
            let mut snapshot = Snapshot::read(step as u64 + 1, dev.paths());
            let face = if variant == 0 {
                dejavu::sans::regular()
            } else {
                dejavu::serif::regular()
            };
            snapshot.files.last_mut().unwrap().1 = Ok(face.to_vec());
            dev.apply_snapshot(&mut reader, snapshot);
            let transaction = reader.frame().unwrap();
            assert_eq!(
                transaction
                    .ops
                    .iter()
                    .filter(|op| matches!(op, Op::Load(1, _)))
                    .count(),
                1
            );
            let damage = scene.apply(&transaction).unwrap();
            let retired = gpu.draw(&scene, Some(&damage)).unwrap().unwrap();
            assert_eq!(retired, scene.epoch - 1);
            reader.extractor.retire_through(retired);
            let pixels = gpu.readback().unwrap();
            gpu.draw(&scene, None).unwrap();
            let full = gpu.readback().unwrap();
            assert!(
                pixels
                    .iter()
                    .zip(&full)
                    .all(|(left, right)| left.abs_diff(*right) <= 1)
            );
            if let Some(expected) = &references[variant] {
                let max_error = full
                    .iter()
                    .zip(expected)
                    .map(|(left, right)| left.abs_diff(*right))
                    .max()
                    .unwrap();
                assert!(max_error <= 1, "step {step} max error {max_error}");
            } else {
                references[variant] = Some(full);
            }
        }
        assert!(references[0] != references[1]);
    }

    #[test]
    fn color_skips_layout_and_type_preserves_anchor_and_matches_fresh_pixels() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        let before = reader.ui.layout.text_stats().unwrap();
        reader.switch_colors();
        let (transaction, stats) = reader.frame_stats();
        assert!(transaction.is_some());
        assert_eq!((stats.measured, stats.arranged), (0, 0));
        let after = reader.ui.layout.text_stats().unwrap();
        assert_eq!(
            (before.shapes, before.layouts),
            (after.shapes, after.layouts)
        );
        assert!(reader.frame().is_none());
        reader.switch_type();
        let (_, stats) = reader.frame_stats();
        assert!(stats.measured > 0);
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(SAMPLE.into());
        fresh.switch_colors();
        fresh.switch_type();
        fresh.resize(size(960.));
        fresh.frame();
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        for scale in [1., 1.5] {
            let image = |reader: &Reader| {
                syna::render::cpu_frame_scaled(
                    reader.extractor.scene(),
                    (960. * scale) as u16,
                    (420. * scale) as u16,
                    scale,
                )
            };
            assert!(image(&reader).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
        }
    }

    #[test]
    fn switched_rtl_reader_matches_a_fresh_layout_at_both_scales() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        let mut fresh = Reader::new(SAMPLE.into());
        for _ in 0..3 {
            reader.switch_language();
            reader.frame();
            fresh.switch_language();
        }
        fresh.resize(size(960.));
        fresh.frame();
        assert!(reader.frame().is_none());
        for scale in [1., 1.5] {
            let image = |reader: &Reader| {
                syna::render::cpu_frame_scaled(
                    reader.extractor.scene(),
                    (960. * scale) as u16,
                    (420. * scale) as u16,
                    scale,
                )
            };
            assert!(image(&reader).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
        }
    }

    #[test]
    fn independent_view_scopes_survive_row_recycling() {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.column();
        let mut left = MarkdownView::mount(&mut ui, root, "First paragraph\n\n".repeat(80));
        let mut right = MarkdownView::mount(&mut ui, root, "Second paragraph".into());
        ui.world.set(left.root(), Theme::TEXT, 123).unwrap();
        ui.world.set(left.root(), Theme::SCALE, 1.5).unwrap();
        for view in [&mut left, &mut right] {
            view.resize(&mut ui, size(400.));
            view.update(&mut ui).unwrap();
        }
        let key = left.key(0);
        let old = left.list().mounted(key).unwrap();
        left.scroll(2000.);
        left.update(&mut ui).unwrap();
        assert!(left.list().mounted(key).is_none());
        Colors::DARK.apply(&mut ui.world).unwrap();
        left.scroll(-2000.);
        for (view, color, font_size) in
            [(&mut left, 123, 25.5), (&mut right, Colors::DARK.text, 17.)]
        {
            view.update(&mut ui).unwrap();
            let row = view.list().mounted(view.key(0)).unwrap();
            let label = ui.world.children(row).next().unwrap();
            assert_eq!(
                ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
                color
            );
            assert_eq!(
                ui.world.resolve(label, TextStyle::SIZE).unwrap().value,
                font_size
            );
        }
        assert_ne!(left.list().mounted(key), Some(old));
    }

    #[test]
    fn idle_deadlines_finish_measurement_after_a_resize_and_heading_jump() {
        let mut reader = Reader::new(
            (0..1000)
                .map(|index| format!("# Heading {index}\n\n"))
                .collect(),
        );
        reader.resize(size(730.));
        reader.frame_at(Duration::ZERO, true);
        reader.resize(size(420.));
        reader.view.jump(500);
        let mut now = Duration::from_millis(10);
        let mut frames = 0;
        loop {
            let (_, stats) = reader.frame_at(now, true);
            reader
                .extractor
                .retire_through(reader.extractor.scene().epoch);
            assert_eq!(reader.view.active_heading(), 500);
            assert_eq!(reader.view.list().row_top(reader.view.key(500)), Some(0.));
            if !reader.view.list().pending_measurements() {
                break;
            }
            let next = stats.next_deadline.expect("idle refinement needs a wakeup");
            assert!(next > now);
            now = next;
            frames += 1;
            assert!(frames <= 130);
        }
        assert!(frames >= 125);
    }

    #[test]
    fn tall_paragraph_keeps_its_text_position_through_a_drag() {
        let mut reader = Reader::new("word ".repeat(1200));
        reader.resize(size(510.));
        reader.frame();
        reader.scroll(680.);
        reader.frame();
        let initial = reader.offset();
        for width in [460., 410., 360., 310., 360., 410., 460., 510.] {
            reader.resize(size(width));
            reader.frame();
            if width == 310. {
                assert!(reader.offset() > initial * 1.3);
            }
        }
        assert!(
            (reader.offset() - initial).abs() < 1.,
            "{}",
            reader.offset()
        );
    }

    #[test]
    fn anchor_survives_reflow_and_prepend_and_matches_fresh_pixels() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        assert_eq!(anchor.1, -7.);
        reader.resize(size(360.));
        reader.frame();
        assert_eq!(first(&reader), anchor);
        assert!(reader.outline.is_empty());
        let next = format!("New introduction\n\n{SAMPLE}");
        reader.view.replace(&mut reader.ui, next.clone());
        reader.frame();
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(next);
        fresh.resize(size(360.));
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        assert_eq!(reader.view.document(), fresh.view.document());
        let image = |reader: &Reader| syna::render::cpu_frame(reader.extractor.scene(), 360, 420);
        assert_eq!(
            image(&reader).data_as_u8_slice(),
            image(&fresh).data_as_u8_slice()
        );
    }

    #[test]
    fn outline_and_floating_control_share_pointer_and_accessible_targets() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.click([48., 390.]);
        reader.click([120., 390.]);
        reader.frame();
        assert!(reader.dark && reader.large);
        reader.control("Use light theme");
        reader.control("Use normal text");
        reader.frame();
        assert!(!reader.dark && !reader.large);
        let tree = reader.tree(1.5);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.role() == Role::Heading && node.level() == Some(1))
        );
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some("In the field"))
            .unwrap();
        reader.access(*id, Action::Focus);
        reader.frame();
        assert_eq!(reader.tree(1.5).focus, *id);
        assert_eq!(reader.offset(), 0.);
        reader.access(*id, Action::Click);
        reader.frame();
        assert_eq!(reader.offset(), reader.view.headings()[2].1);
        reader.click([930., 390.]);
        assert_eq!(reader.offset(), 0.);
        let rect = reader.ui.layout.geometry(reader.outline[1].1).unwrap().0;
        reader.click([rect.x + 1., rect.y + 1.]);
        assert_eq!(reader.offset(), reader.view.headings()[1].1);
        reader.control("Back to top");
        assert_eq!(reader.offset(), 0.);
    }

    #[test]
    fn long_tokens_wrap_in_paragraphs_and_fences() {
        let token = "abcdef012345".repeat(40);
        let mut reader = Reader::new(format!("{token}\n\n```\n{token}\n```"));
        reader.resize(size(340.));
        reader.frame();
        for index in 0..2 {
            let row = reader.view.list().mounted(reader.view.key(index)).unwrap();
            let rect = reader.ui.layout.geometry(row).unwrap().0;
            assert!(rect.size.height > 100.);
            reader.scroll(rect.size.height);
            reader.frame();
        }
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;

    fn setup(source: &str) -> Reader {
        let mut reader = Reader::new(source.into());
        reader.resize(Size {
            width: 580.,
            height: 320.,
        });
        reader.frame();
        reader
    }

    fn select(reader: &mut Reader, start: usize, end: usize) {
        assert!(reader.edit(Command::Custom(Edit::Select {
            anchor: Caret::at(start),
            focus: Caret::at(end)
        })));
    }

    #[test]
    fn inline_edits_restore_rendered_rows_when_focus_moves_and_editing_ends() {
        let source = "First **bold**.\n\nSecond *word*.";
        let mut reader = setup(source);
        let keys = [reader.view.key(0), reader.view.key(1)];
        reader.toggle();
        let first = source.find("bold").unwrap();
        select(&mut reader, first, first);
        assert!(reader.edit(Command::Custom(Edit::Insert("é".into()))));
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].text, "First **ébold**.");
        let second = reader.view.document().source().find("word").unwrap();
        select(&mut reader, second, second);
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].text, "First ébold.");
        assert_eq!(reader.view.document().blocks[1].text, "Second *word*.");
        reader.toggle();
        reader.frame();
        assert_eq!([reader.view.key(0), reader.view.key(1)], keys);
        assert_eq!(
            *reader.view.document(),
            syna_markdown::Document::parse(source.replace("bold", "ébold"))
        );
    }

    #[test]
    fn empty_preedit_without_composition_keeps_the_editor_scrolled_away_from_the_caret() {
        let mut reader = setup(crate::SAMPLE);
        reader.toggle();
        let byte = crate::SAMPLE.find("seconds = 10").unwrap();
        select(&mut reader, byte, byte);
        reader.frame();
        assert!(reader.offset() > 0.);
        reader.scroll(-f32::MAX);
        reader.frame();
        assert_eq!(reader.offset(), 0.);

        reader.preedit(String::new(), None);
        reader.frame();
        assert_eq!(reader.offset(), 0.);
        assert_eq!(reader.view.selection(), (Caret::at(byte), Caret::at(byte)));
    }

    #[test]
    fn mermaid_fence_replaces_native_layers_with_editable_source_and_back() {
        let source = "```mermaid\nflowchart LR\nStart --> Finish\n```";
        let mut reader = setup(source);
        let layers = |reader: &Reader| {
            reader
                .extractor
                .scene()
                .items()
                .iter()
                .filter(|item| matches!(item.visual.paint, syna::scene::Paint::Layer(_)))
                .count()
        };
        let initial = layers(&reader);
        reader.toggle();
        let start = source.find("Finish").unwrap();
        select(&mut reader, start, start + "Finish".len());
        assert!(reader.edit(Command::Custom(Edit::Insert("Done".into()))));
        reader.frame();
        assert!(layers(&reader) < initial);
        reader.toggle();
        reader.frame();
        assert_eq!(layers(&reader), initial);
        assert_eq!(
            reader.view.source().to_string(),
            source.replace("Finish", "Done")
        );
    }

    #[test]
    fn grid_columns_align_wrap_and_recycle_as_one_block() {
        let table = crate::SAMPLE
            .split_once("| Target")
            .unwrap()
            .1
            .split_once("\n\n")
            .unwrap()
            .0;
        let mut reader = setup(&format!("| Target{table}\n\n{}", "More\n\n".repeat(40)));
        let key = reader.view.key(0);
        let grid = reader.view.list().mounted(key).unwrap();
        let geometry = |reader: &Reader| {
            reader
                .ui
                .world
                .children(grid)
                .map(|cell| reader.ui.layout.geometry(cell).unwrap().0)
                .collect::<Vec<_>>()
        };
        let wide = geometry(&reader);
        assert_eq!(wide.len(), 12);
        for row in wide.chunks(3) {
            for (cell, header) in row.iter().zip(&wide) {
                assert_eq!(cell.x, header.x);
                assert_eq!(cell.size.width, header.size.width);
            }
        }
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let table = tree
            .state()
            .focus()
            .unwrap()
            .filtered_children(&accesskit_consumer::common_filter)
            .find(|node| matches!(node.role(), Role::Table | Role::Grid))
            .unwrap();
        assert_eq!(table.data().column_count(), Some(3));
        assert_eq!(table.data().row_count(), Some(4));
        let rows: Vec<_> = table
            .filtered_children(&accesskit_consumer::common_filter)
            .collect();
        assert_eq!(rows.len(), 4);
        for (row_index, row) in rows.iter().enumerate() {
            assert_eq!(row.children().len(), 3);
            for (column_index, cell) in row.children().enumerate() {
                assert_eq!(cell.data().row_index(), Some(row_index));
                assert_eq!(cell.data().column_index(), Some(column_index));
            }
        }
        #[cfg(target_os = "macos")]
        {
            // Mirror both the adapter's AXRows selector guard and enumeration.
            // Checking filtered_children alone missed the empty native table.
            assert_eq!(table.role(), Role::Grid);
            assert!(table.is_container_with_selectable_children());
            let native_rows = table.items(accesskit_consumer::common_filter);
            assert!(
                native_rows
                    .map(|row| row.id())
                    .eq(rows.iter().map(|row| row.id()))
            );
            assert!(rows.iter().all(|row| row.role() == Role::TreeItem));
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(table.role(), Role::Table);
            assert!(rows.iter().all(|row| row.role() == Role::Row));
        }
        assert_eq!(
            rows[0].children().next().unwrap().role(),
            Role::ColumnHeader
        );
        let south = rows[2].children().nth(1).unwrap();
        assert_eq!(south.role(), Role::Cell);
        assert_eq!(south.value().as_deref(), Some("South"));
        assert_eq!(south.bounding_box().unwrap().x0, f64::from(wide[7].x));
        if let Some(path) = std::env::var_os("SYNA_TABLE_PREVIEW") {
            std::fs::write(
                path,
                syna::render::cpu_frame(reader.extractor.scene(), 580, 320)
                    .into_png()
                    .unwrap(),
            )
            .unwrap();
        }
        reader.resize(Size {
            width: 340.,
            height: 320.,
        });
        reader.frame();
        let narrow = geometry(&reader);
        assert!(narrow[6].size.height > wide[6].size.height);
        assert_eq!(narrow[7].size.height, narrow[6].size.height);
        reader.scroll(f32::MAX);
        reader.frame();
        assert!(!reader.ui.world.contains(grid));
        reader.scroll(-f32::MAX);
        reader.frame();
        let remounted = reader.view.list().mounted(key).unwrap();
        assert_eq!(reader.ui.world.children(remounted).count(), 12);
    }

    #[test]
    fn table_row_highlight_and_selection_survive_cell_focus_and_clear_on_exit() {
        let mut reader = setup(
            "Before\n\n| Target | Direction |\n|---|---|\n| Vega | Overhead |\n| Lagoon | South |\n\nAfter",
        );
        reader
            .ui
            .set_screen_reader_override(Some(ScreenReader::Active));
        let document = reader.tree(1.).focus;
        let table = reader
            .tree(1.)
            .nodes
            .into_iter()
            .find(|(_, node)| matches!(node.role(), Role::Grid | Role::Table))
            .unwrap()
            .0;
        reader.request(table, Action::Focus, None);
        let check = |reader: &mut Reader, expected: Option<usize>| {
            reader.frame();
            let tree = reader.tree(1.);
            let selected: Vec<_> = tree
                .nodes
                .iter()
                .filter(|(_, node)| {
                    matches!(node.role(), Role::Row | Role::TreeItem)
                        && node.is_selected() == Some(true)
                })
                .map(|(_, node)| node.row_index().unwrap())
                .collect();
            assert_eq!(selected, expected.into_iter().collect::<Vec<_>>());
            let grid = reader.view.list().mounted(reader.view.key(1)).unwrap();
            let world = &reader.ui.world;
            let highlight = syna::theme::Colors::resolve(world, reader.view.root()).selection;
            assert_eq!(world.children(grid).count(), 6);
            for (index, cell) in world.children(grid).enumerate() {
                let fill = world
                    .resolve(cell, syna::core::PaintStyle::BACKGROUND)
                    .unwrap()
                    .value;
                assert_eq!(fill.color == highlight, Some(index / 2) == expected);
            }
            tree.focus
        };
        use Movement::{Down, Right, Up};
        assert_eq!(check(&mut reader, Some(0)), table);
        for (movement, selected) in [
            (Down, Some(1)),
            (Down, Some(2)),
            (Down, None),
            (Up, Some(2)),
            (Up, Some(1)),
            (Up, Some(0)),
            (Up, None),
            (Down, Some(0)),
            (Down, Some(1)),
        ] {
            assert!(reader.view.navigate_reading(&reader.ui, movement));
            assert_eq!(check(&mut reader, selected) == table, selected.is_some());
        }
        assert!(reader.view.navigate_reading(&reader.ui, Right));
        assert_ne!(check(&mut reader, Some(1)), table);
        reader.request(document, Action::Focus, None);
        assert_eq!(check(&mut reader, None), document);
        reader.request(table, Action::Focus, None);
        assert_eq!(check(&mut reader, Some(0)), table);
        reader.toggle();
        check(&mut reader, None);
    }

    #[test]
    fn accessible_table_arrows_follow_readable_cell_children() {
        for language in [0, 3, 4] {
            check_table_navigation(language);
        }
    }

    fn check_table_navigation(language: usize) {
        let mut reader = setup(
            "Before\n\n| Target | Direction | Instrument |\n|---|---|---|\n| Vega | Overhead | Naked eye |\n| Lagoon Nebula | South | Binoculars |\n\nAfter",
        );
        reader.set_language(language);
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let document = tree.state().focus().unwrap();
        let reading_order = document.document_range().text();
        assert!(reading_order.find("Before").unwrap() < reading_order.find("Target").unwrap());
        assert!(reading_order.find("Binoculars").unwrap() < reading_order.find("After").unwrap());
        let table = document
            .filtered_children(&accesskit_consumer::common_filter)
            .nth(1)
            .unwrap();
        let first = table
            .filtered_children(&accesskit_consumer::common_filter)
            .next()
            .unwrap()
            .children()
            .next()
            .unwrap();
        let label = first
            .filtered_children(&accesskit_consumer::common_filter)
            .next()
            .unwrap();
        assert_eq!(label.role(), Role::Label);
        assert_eq!(label.value().as_deref(), Some("Target"));
        assert_eq!(
            document.document_range().text().matches("Target").count(),
            1
        );
        reader.request(table.locate().0, Action::Focus, None);
        reader.frame();
        let step = |reader: &mut Reader, direction, expected| {
            assert!(reader.view.navigate_reading(&reader.ui, direction));
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let focus = tree.state().focus().unwrap();
            assert_eq!(focus.role(), Role::Label);
            assert_eq!(focus.value().as_deref(), Some(expected));
            assert!(focus.bounding_box().is_some());
        };
        reader
            .ui
            .set_screen_reader_override(Some(ScreenReader::Active));
        use Movement::{Down, Left, Right, Up};
        step(&mut reader, Right, "Target");
        reader.request(first.locate().0, Action::Focus, None);
        assert_eq!(reader.tree(1.).focus, label.locate().0);
        for (direction, expected) in [
            (Right, "Direction"),
            (Down, "Overhead"),
            (Up, "Direction"),
            (Right, "Instrument"),
            (Right, "Vega"),
            (Left, "Instrument"),
            (Down, "Naked eye"),
            (Right, "Lagoon Nebula"),
            (Right, "South"),
            (Right, "Binoculars"),
            (Right, "After"),
        ] {
            step(&mut reader, direction, expected);
        }
        assert!(!reader.view.navigate_reading(&reader.ui, Right));
        reader.request(label.locate().0, Action::Focus, None);
        assert_eq!(reader.tree(1.).focus, label.locate().0);
        step(&mut reader, Left, "Before");
    }

    #[test]
    fn reading_cells_scrolls_tall_tables_and_ignores_stale_requests() {
        let source = format!(
            "| A | B |\n|---|---|\n{}",
            "| First | Second |\n".repeat(32)
        );
        let mut reader = setup(&source);
        reader.view.step_reading_focus(true);
        assert!(reader.view.step_table(&reader.ui, Movement::Left));
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let last = tree.state().focus().unwrap();
        assert_eq!(last.value().as_deref(), Some("Second"));
        assert!(reader.offset() > 0.);
        assert!(
            last.bounding_box().unwrap().y1
                <= f64::from(reader.size.height - reader.footer()) + 0.1
        );
        reader.view.replace(&mut reader.ui, "Changed".into());
        reader.frame();
        reader.request(last.locate().0, Action::Focus, None);
        let current = reader.tree(1.);
        assert!(
            current
                .nodes
                .iter()
                .any(|(id, node)| *id == current.focus && node.role() == Role::Document)
        );
    }

    #[test]
    fn table_hit_testing_and_edits_preserve_cell_source() {
        let source = "| Name | Place |\n|:---|---:|\n| **Vega** | East |\n| Deneb | West |";
        let mut reader = setup(source);
        let grid = reader.view.list().mounted(reader.view.key(0)).unwrap();
        let cell = reader.ui.world.children(grid).nth(3).unwrap();
        let label = reader.ui.world.children(cell).next().unwrap();
        let rect = reader.ui.layout.geometry(label).unwrap().0;
        reader.drag([rect.x + 1., rect.y + 6.], false);
        let start = source.find("East").unwrap();
        assert_eq!(reader.view.selection().1.byte, start);
        reader.toggle();
        reader.frame();
        assert!((reader.view.caret().unwrap().x - rect.x).abs() < 2.);
        select(&mut reader, start, start + 4);
        reader.edit(Command::Custom(Edit::Insert("北".into())));
        reader.frame();
        assert_eq!(
            reader.view.source().to_string(),
            source.replace("East", "北")
        );
        reader.edit(Command::Undo);
        reader.toggle();
        reader.frame();
        assert_eq!(reader.view.source().to_string(), source);
    }

    #[test]
    fn table_navigation_copy_links_and_empty_cell_insertion() {
        let source = "| Star | Place |\n|:---|:---:|\n| [Vega](local) | East |\n| Deneb |  |";
        let mut reader = setup(source);
        reader.focus_link(false);
        assert_eq!(reader.view.destination(), Some("local"));
        let start = source.find("Vega").unwrap();
        let end = source.find("East").unwrap() + 4;
        select(&mut reader, start, end);
        reader.frame();
        let mut clipboard = Memory(String::new());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Copy, &mut clipboard)
        );
        assert_eq!(clipboard.0, "Vega\tEast");
        reader.toggle();
        select(&mut reader, end - 4, end - 4);
        reader.edit(Command::Custom(Edit::Move {
            direction: syna::edit::Movement::Down,
            extend: false,
        }));
        reader.frame();
        let caret = reader.view.selection().1.byte;
        assert!(
            source.rfind("  |").unwrap() <= caret && caret < source.len(),
            "{caret}"
        );
        reader.edit(Command::Custom(Edit::Insert("West".into())));
        reader.frame();
        reader.toggle();
        reader.frame();
        assert_eq!(
            reader.view.document().blocks[0].text,
            "Star\tPlace\nVega\tEast\nDeneb\tWest"
        );
    }

    #[test]
    fn mirrored_reader_preserves_link_hits_and_visual_caret_motion() {
        let source = "[Guide](https://example.org) שלום 123";
        let mut reader = setup(source);
        reader.resize(Size {
            width: 960.,
            height: 420.,
        });
        reader.frame();
        for _ in 0..5 {
            reader.switch_language();
            reader.frame();
            let row = reader.view.list().mounted(reader.view.key(0)).unwrap();
            let label = reader.ui.world.children(row).next().unwrap();
            let bounds = reader.ui.layout.geometry(label).unwrap().0;
            assert!(reader.click([bounds.x + 9., bounds.y + 6.]));
            assert_eq!(reader.view.destination(), Some("https://example.org"));
        }
        for language in [3, 4] {
            reader.set_language(language);
            reader.frame();
            assert!(reader.rtl());
            reader.toggle();
            reader.frame();
            let byte = source.find('ו').unwrap();
            select(&mut reader, byte, byte);
            reader.edit(Command::Custom(Edit::Move {
                direction: Movement::Right,
                extend: false,
            }));
            assert_eq!(reader.view.selection().1.byte, source.find('ל').unwrap());
            reader.edit(Command::Custom(Edit::Move {
                direction: Movement::Left,
                extend: false,
            }));
            assert_eq!(reader.view.selection().1.byte, byte);
            assert_eq!(reader.view.source().to_string(), source);
            reader.toggle();
            reader.frame();
        }
    }

    #[test]
    fn tamil_caret_skips_vowel_sign_and_undo_restores_the_cluster() {
        let mut reader = setup("கி அ");
        reader.set_language(2);
        reader.toggle();
        reader.frame();
        select(&mut reader, 0, 0);
        reader.edit(Command::Custom(Edit::Move {
            direction: Movement::Right,
            extend: false,
        }));
        assert_eq!(reader.view.selection().1.byte, "கி".len());
        reader.edit(Command::Custom(Edit::Backspace));
        assert_eq!(reader.view.source().to_string(), " அ");
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "கி அ");
    }

    #[test]
    fn switching_locale_refreshes_offscreen_empty_cells_and_window_name() {
        let mut reader = setup(&format!(
            "{}| A | B |\n|---|---|\n|  | x |",
            "Paragraph\n\n".repeat(40)
        ));
        let tree = reader.tree(1.);
        let blank = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Blank"))
            .unwrap()
            .0;
        reader.switch_language();
        reader.frame();
        let tree = reader.tree(1.);
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == blank && node.label() == Some("En blanco"))
        );
        assert!(tree.nodes.iter().any(
            |(_, node)| node.role() == Role::Window && node.label() == Some("Sala de lectura")
        ));
    }

    #[test]
    fn translated_controls_fit_minimum_width() {
        let mut reader = setup("one two three");
        reader.resize(Size {
            width: 340.,
            height: 300.,
        });
        for language in 0..LANGUAGES.len() {
            reader.set_language(language);
            assert_eq!(
                reader.window_title().contains("Reading room"),
                language == 0
            );
            assert_controls_fit(&mut reader);
        }
        // Exercise expansion beyond the shipped translations.
        reader.catalogs[1] = Some(Arc::new(
            syna::l10n::Catalog::new("es", "edit = Editar texto", &[("Edit", None, "edit")])
                .unwrap(),
        ));
        reader.set_language(1);
        assert_controls_fit(&mut reader);
        assert_eq!(
            reader.ui.semantics(reader.mode_label()).unwrap().name,
            "Editar texto"
        );
    }

    fn assert_controls_fit(reader: &mut Reader) {
        reader.frame();
        let title = reader.window_title();

        for parent in [reader.status, reader.theme_button, reader.toggle] {
            let area = reader.ui.layout.geometry(parent.0).unwrap().0;
            for child in reader.ui.world.children(parent.0) {
                let label = reader.ui.layout.label(child).unwrap();
                let paragraph = label.paragraph.as_ref().unwrap();
                assert_eq!(paragraph.missing, 0);
                assert!(
                    label.bounds.x >= area.x - 0.1
                        && label.bounds.x + paragraph.size.width <= area.x + area.size.width + 0.1
                        && paragraph.size.height <= area.size.height + 0.1,
                    "{title} {:?} {:?} {:?}",
                    area,
                    label.bounds,
                    paragraph.size
                );
            }
        }
    }

    #[test]
    fn word_count_tracks_committed_edits_and_restores_with_undo() {
        let mut reader = setup("one\ntwo שלוש");
        reader.toggle();
        select(&mut reader, 3, 4);
        reader.edit(Command::Custom(Edit::Backspace));
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader
            .view
            .preedit(&mut reader.ui, " one two ".into(), None);
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader.view.commit_ime(&mut reader.ui, " தமிழ் ");
        reader.frame();
        assert_eq!(reader.view.word_count(), 4);
        reader.edit(Command::Undo);
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader.edit(Command::Undo);
        reader.frame();
        assert_eq!(reader.view.word_count(), 3);
        assert_eq!(
            reader.ui.semantics(reader.count_label()).unwrap().name,
            "\u{2068}3\u{2069} words"
        );
    }

    #[test]
    fn locale_switches_preserve_the_editor_and_update_accessibility() {
        let mut reader = setup("First paragraph");
        reader.resize(Size {
            width: 960.,
            height: 420.,
        });
        reader.toggle();
        select(&mut reader, 0, 5);
        reader.edit(Command::Custom(Edit::Insert("Next".into())));
        select(&mut reader, 1, 3);
        reader.frame();
        let selection = reader.view.selection();
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        for (caption, accessible) in [
            ("Ver", "Ver documento"),
            ("காண்க", "ஆவணத்தைக் காண்க"),
            ("عرض", "عرض المستند"),
            ("תצוגה", "הצגת המסמך"),
            ("View", "View document"),
        ] {
            reader.switch_language();
            reader.frame();
            assert!(reader.view.composing());
            assert_eq!(reader.view.selection(), selection);
            assert_eq!(reader.view.source().to_string(), "Next paragraph");
            assert_eq!(reader.ui.input().focus(), Some(reader.view.root()));
            assert_eq!(
                reader
                    .ui
                    .world
                    .resolve(reader.mode_label(), Label::TEXT)
                    .unwrap()
                    .value,
                caption
            );
            assert!(
                reader
                    .tree(1.)
                    .nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(accessible)),
                "{accessible}"
            );
            let bounds = reader.ui.accessible_bounds(reader.view.root()).unwrap();
            assert_eq!(bounds.x, if reader.rtl() { 0. } else { reader.side });
            assert_eq!(
                fonts().paragraph(caption, 15., 1., 200.).missing,
                0,
                "{caption}"
            );
        }
        reader.view.preedit(&mut reader.ui, String::new(), None);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "First paragraph");
    }

    #[test]
    fn theme_switches_preserve_composition_focus_selection_and_undo() {
        let mut reader = setup("First paragraph");
        reader.toggle();
        select(&mut reader, 0, 5);
        reader.edit(Command::Custom(Edit::Insert("Next".into())));
        select(&mut reader, 1, 3);
        reader.frame();
        let selection = reader.view.selection();
        reader.switch_colors();
        reader.frame();
        assert_eq!(reader.view.selection(), selection);
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        reader.frame();
        for _ in 0..2 {
            reader.switch_type();
            reader.switch_colors();
            reader.frame();
            assert!(reader.view.composing());
            assert!(reader.view.caret().is_some());
            assert_eq!(reader.ui.input().focus(), Some(reader.view.root()));
            assert_eq!(reader.view.source().to_string(), "Next paragraph");
        }
        reader.view.preedit(&mut reader.ui, String::new(), None);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "First paragraph");
    }

    #[test]
    fn edit_splits_merges_undoes_and_preserves_original_bytes() {
        let original = "# Title\r\n\r\nOne **two**.\r\n\r\nThree ✅";
        let mut reader = setup(original);
        reader.toggle();
        reader.frame();
        reader.toggle();
        assert_eq!(reader.view.source().to_string(), original);
        let start = original.find("two").unwrap();
        select(&mut reader, start, start);
        reader.toggle();
        reader.frame();
        assert_eq!(reader.view.document().blocks[1].text, "One **two**.");
        assert!(reader.view.caret().is_some());
        select(
            &mut reader,
            original.find("One").unwrap(),
            original.find("Three").unwrap(),
        );
        assert!(reader.edit(Command::Custom(Edit::Insert("Merged ".into()))));
        reader.frame();
        assert_eq!(
            reader.view.source().to_string(),
            "# Title\r\n\r\nMerged Three ✅"
        );
        for _ in 0..2 {
            reader.edit(Command::Custom(Edit::Newline));
        }
        reader.frame();
        assert_eq!(reader.view.document().blocks.len(), 3);
        for _ in 0..3 {
            assert!(reader.edit(Command::Undo));
        }
        assert_eq!(reader.view.source().to_string(), original);
        assert!(reader.edit(Command::Redo));
        reader.toggle();
        reader.frame();
        assert_eq!(
            *reader.view.document(),
            syna_markdown::Document::parse(reader.view.source().to_string())
        );
    }

    #[test]
    fn empty_document_composition_and_grapheme_history() {
        let mut reader = setup("");
        reader.toggle();
        reader.frame();
        assert!(reader.view.caret().is_some());
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        reader.frame();
        assert_eq!(reader.view.source().len_bytes(), 0);
        reader.view.commit_ime(&mut reader.ui, "日本");
        reader.frame();
        assert_eq!(reader.view.source().to_string(), "日本");
        reader.edit(Command::Custom(Edit::Insert("👩‍💻".into())));
        reader.edit(Command::Custom(Edit::Backspace));
        assert_eq!(reader.view.source().to_string(), "日本");
        for _ in 0..3 {
            reader.edit(Command::Undo);
        }
        reader.frame();
        assert_eq!(reader.view.source().len_bytes(), 0);
    }

    #[test]
    fn destination_change_recycles_stale_link_and_tab_reaches_new_target() {
        let mut reader = setup("[one][id]\n\n[id]: https://first");
        assert!(reader.view.focus_link(&mut reader.ui, false));
        let tree = reader.tree(1.);
        let old = tree.focus;
        assert_eq!(reader.view.destination(), Some("https://first"));
        reader.toggle();
        let end = reader.view.source().len_bytes();
        select(&mut reader, end - 5, end);
        reader.edit(Command::Custom(Edit::Insert("second".into())));
        reader.toggle();
        reader.frame();
        reader.access(old, Action::Click);
        assert!(reader.external.is_none());
        assert!(reader.view.focus_link(&mut reader.ui, true));
        reader.activate();
        assert_eq!(reader.external.as_deref(), Some("https://second"));
    }

    #[test]
    fn styled_fonts_and_caret_survive_recycling_and_structural_edits() {
        let source = format!(
            "Plain **bold** *emphasis* `code`\n\n- first\n- second\n\n{}",
            "Paragraph.\n\n".repeat(45)
        );
        let mut reader = setup(&source);
        let row = reader.view.list().mounted(reader.view.key(0)).unwrap();
        let label = reader.ui.world.children(row).next().unwrap();
        let paragraph = reader
            .ui
            .layout
            .label(label)
            .unwrap()
            .paragraph
            .as_ref()
            .unwrap();
        let fonts: Vec<_> = paragraph
            .lines
            .iter()
            .flat_map(|line| line.runs.iter().map(|run| run.font))
            .collect();
        for font in [0, 1, 2, 4] {
            assert!(fonts.contains(&font), "missing font {font} in {fonts:?}");
        }
        reader.toggle();
        let start = source.find("- second").unwrap();
        select(&mut reader, start, start);
        reader.edit(Command::Custom(Edit::Insert("  ".into())));
        reader.frame();
        assert_eq!(
            reader.view.document().blocks[2].kind,
            Kind::Item { depth: 2 }
        );
        reader.scroll(2000.);
        reader.frame();
        assert!(!reader.ui.world.contains(row));
        reader.edit(Command::Undo);
        reader.frame();
        assert!(reader.view.caret().is_some());
        select(&mut reader, 0, 0);
        reader.edit(Command::Custom(Edit::Insert("```\n".into())));
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].kind, Kind::Code);
        reader.toggle();
        reader.scroll(-f32::MAX);
        reader.frame();
        let mut fresh = setup(&reader.view.source().to_string());
        fresh.frame();
        assert_eq!(reader.view.document(), fresh.view.document());
        let image = |reader: &Reader| syna::render::cpu_frame(reader.extractor.scene(), 580, 320);
        assert!(image(&reader).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
    }

    #[test]
    fn mac_filter_keeps_rendered_text_beyond_the_viewport() {
        use accesskit_consumer::common_filter;
        let mut reader = setup(&format!(
            "# Title\n\nRead **this**.\n\n{}Last",
            "Body\n\n".repeat(30)
        ));
        let tree = accesskit_consumer::Tree::new(reader.tree(2.), true);
        let document = tree.state().focus().unwrap();
        assert_eq!(document.role(), Role::Document);
        assert!(document.bounding_box().is_some());
        assert!(
            document
                .document_range()
                .text()
                .starts_with("Title\nRead this.\n")
        );
        let children: Vec<_> = document.filtered_children(&common_filter).collect();
        assert_eq!(children[0].role(), Role::Heading);
        let title = children[0]
            .filtered_children(&common_filter)
            .next()
            .unwrap();
        assert_eq!(title.value().as_deref(), Some("Title"));
        assert_eq!(children[1].role(), Role::Label);
        assert_eq!(children[1].value().as_deref(), Some("Read this."));
        assert_eq!(children[2].value().as_deref(), Some("Body"));
        for node in [title, children[1], children[2]] {
            assert!(node.supports_action(Action::Focus, &common_filter));
            reader.request(node.locate().0, Action::Focus, None);
            let focused = accesskit_consumer::Tree::new(reader.tree(2.), true);
            assert_eq!(focused.state().focus_id(), Some(node.id()));
        }
        reader.request(document.locate().0, Action::Focus, None);
        let last = children.last().unwrap();
        assert_eq!(last.value().as_deref(), Some("Last"));
        assert!(last.bounding_box().is_none());
        reader.request(last.locate().0, Action::ScrollIntoView, None);
        reader.frame();
        let scrolled = accesskit_consumer::Tree::new(reader.tree(2.), true);
        assert!(
            scrolled
                .state()
                .node_by_id(last.id())
                .unwrap()
                .bounding_box()
                .is_some()
        );
        assert_eq!(
            scrolled.state().focus().unwrap().document_range().text(),
            document.document_range().text()
        );
    }

    #[test]
    fn reading_steps_visit_each_nonempty_block_once_in_both_directions() {
        let mut reader = setup(&format!(
            "# Title\n\n{}\n\n> Quote\n\n---\n\n## Next\n\n- One\n- Two\n- Three\n- Four\n",
            "A wrapped paragraph. ".repeat(24)
        ));
        let expected: Vec<_> = reader
            .view
            .document()
            .blocks
            .iter()
            .filter(|block| !block.text.trim().is_empty())
            .map(|block| block.text.clone())
            .collect();
        assert_eq!(expected.len(), 8);
        for (forward, text) in expected
            .iter()
            .map(|text| (true, text))
            .chain(expected.iter().rev().skip(1).map(|text| (false, text)))
        {
            reader.view.step_reading_focus(forward);
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let focus = tree.state().focus().unwrap();
            assert_eq!(focus.role(), Role::Label);
            assert_eq!(focus.value().as_ref(), Some(text));
            assert!(focus.bounding_box().is_some());
            reader.request(focus.locate().0, Action::ScrollIntoView, None);
            assert_eq!(reader.tree(1.).focus, focus.locate().0);
        }
    }

    #[test]
    fn accessible_link_focus_selects_without_opening_and_document_focus_clears_it() {
        let mut reader = setup("[Link](https://example.org)");
        let tree = reader.tree(1.);
        let target = |role| {
            tree.nodes
                .iter()
                .find(|(_, node)| node.role() == role)
                .unwrap()
                .0
        };
        let document = target(Role::Document);
        let link = target(Role::Link);
        reader.request(link, Action::Focus, None);
        reader.frame();
        assert_eq!(reader.tree(1.).focus, link);
        assert!(reader.external.is_none());
        reader.request(document, Action::Focus, None);
        reader.frame();
        assert_eq!(reader.tree(1.).focus, document);
        assert!(reader.view.destination().is_none());
    }

    #[test]
    fn reading_focus_follows_paging_and_leaves_link_activation_behind() {
        let mut reader = setup(&format!(
            "[Link](https://example.org)\n\n{}",
            "More text\n\n".repeat(30)
        ));
        reader.focus_link(false);
        assert!(reader.view.destination().is_some());
        let document = reader
            .tree(1.)
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == Role::Document)
            .unwrap()
            .0;
        reader.request(document, Action::ScrollDown, None);
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let focus = tree.state().focus().unwrap();
        assert_eq!(focus.role(), Role::Label);
        assert_eq!(focus.value().as_deref(), Some("More text"));
        assert!(focus.bounding_box().is_some());
        reader.activate();
        assert!(reader.external.is_none());
        reader.focus_link(false);
        reader.activate();
        assert_eq!(reader.external.as_deref(), Some("https://example.org"));
    }

    #[test]
    fn resize_keeps_remote_editor_selection_visible_and_accessible() {
        let source = format!("{}{}", "Paragraph.\n\n".repeat(150), "word ".repeat(600));
        let mut reader = setup(&source);
        reader.toggle();
        select(&mut reader, source.len() - 5, source.len() - 1);
        reader.frame();
        let selection = reader.view.selection();
        for width in [340., 690., 450.] {
            reader.resize(Size {
                width,
                height: 320.,
            });
            reader.frame();
            assert_eq!(reader.view.selection(), selection);
            let caret = reader.view.caret().unwrap();
            assert!(
                caret.y >= 0. && caret.y + caret.size.height <= 321.,
                "{caret:?}"
            );
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let editor = tree.state().focus().unwrap();
            assert_eq!(editor.role(), Role::MultilineTextInput);
            assert_eq!(editor.text_selection().unwrap().text(), "word");

            let mut fresh = Reader::new(source.clone());
            fresh.resize(Size {
                width,
                height: 320.,
            });
            fresh.frame();
            fresh.toggle();
            select(&mut fresh, selection.0.byte, selection.1.byte);
            fresh.frame();
            let expected = fresh.view.caret().unwrap();
            assert_eq!((caret.x, caret.size), (expected.x, expected.size));
            let local_y = |reader: &Reader| {
                let key = reader.view.key(150);
                f64::from(reader.view.caret().unwrap().y) - reader.view.list().row_top(key).unwrap()
            };
            assert!((local_y(&reader) - local_y(&fresh)).abs() < 0.01);
            let fresh_tree = accesskit_consumer::Tree::new(fresh.tree(1.), true);
            let fresh_editor = fresh_tree.state().focus().unwrap();
            let selected = editor.text_selection().unwrap();
            let expected = fresh_editor.text_selection().unwrap();
            assert_eq!(
                selected.start().to_global_utf16_index(),
                expected.start().to_global_utf16_index()
            );
            assert_eq!(
                selected.end().to_global_utf16_index(),
                expected.end().to_global_utf16_index()
            );
        }
    }

    #[test]
    fn editor_value_and_utf16_selection_round_trip_across_lines() {
        let source = format!("# Title\n\n{}a👩‍💻 **word**\n", "Body\n\n".repeat(30));
        let mut reader = setup(&source);
        reader.toggle();
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let editor = tree.state().focus().unwrap();
        assert_eq!(editor.role(), Role::MultilineTextInput);
        assert_eq!(editor.value().as_deref(), Some(source.as_str()));
        assert_eq!(editor.document_range().text(), source);
        assert_eq!(editor.line_range_from_index(1).unwrap().text(), "\n");
        assert!(
            editor
                .filtered_children(&accesskit_consumer::common_filter)
                .next()
                .is_none()
        );
        let position = |index| {
            editor
                .text_position_from_global_utf16_index(index)
                .unwrap()
                .to_degenerate_range()
                .to_text_selection()
                .focus
        };
        let start = source[..source.find('👩').unwrap()].encode_utf16().count();
        let selection = TextSelection {
            anchor: position(start),
            focus: position(start + "👩‍💻".encode_utf16().count()),
        };
        reader.request(
            editor.locate().0,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(selection)),
        );
        reader.frame();
        let selected = accesskit_consumer::Tree::new(reader.tree(1.), true);
        assert_eq!(
            selected
                .state()
                .focus()
                .unwrap()
                .text_selection()
                .unwrap()
                .text(),
            "👩‍💻"
        );
        reader.request(
            editor.locate().0,
            Action::ReplaceSelectedText,
            Some(ActionData::Value("✅".into())),
        );
        reader.frame();
        let updated = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let field = updated.state().focus().unwrap();
        assert_eq!(field.value().unwrap(), source.replace("👩‍💻", "✅"));
        assert_eq!(
            field
                .text_selection_focus()
                .unwrap()
                .to_global_utf16_index(),
            start + 1
        );
    }

    #[test]
    fn empty_buffer_and_terminal_newline_have_a_caret_line() {
        for source in ["", "abc\n"] {
            let mut reader = setup(source);
            reader.toggle();
            select(&mut reader, source.len(), source.len());
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let editor = tree.state().focus().unwrap();
            assert_eq!(editor.value().as_deref(), Some(source));
            let caret = editor.text_selection_focus().unwrap();
            assert_eq!(caret.to_line_index(), source.matches('\n').count());
            assert_eq!(caret.to_global_utf16_index(), source.len());
        }
    }

    #[test]
    fn accessible_selection_and_view_copy_respect_cluster_boundaries() {
        let mut reader = setup("a👩‍💻 **word**\n\nNext");
        let tree = reader.tree(1.);
        let run = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextRun)
            .unwrap()
            .0;
        let position = |character_index| TextPosition {
            node: run,
            character_index,
        };
        reader.request(
            tree.focus,
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor: position(1),
                focus: position(2),
            })),
        );
        let mut clipboard = Memory(String::new());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Copy, &mut clipboard)
        );
        assert_eq!(clipboard.0, "👩‍💻");
        reader.toggle();
        reader.edit(Command::Custom(Edit::Insert("λ".into())));
        reader.frame();
        assert_eq!(reader.view.source().to_string(), "aλ **word**\n\nNext");
    }

    #[test]
    fn editing_enter_splits_a_visual_line_and_clipboard_failure_is_atomic() {
        struct Unavailable;
        impl Clipboard for Unavailable {
            fn read(&mut self) -> Option<String> {
                None
            }

            fn write(&mut self, _: &str) -> bool {
                false
            }
        }
        let mut reader = setup("one two");
        reader.toggle();
        select(&mut reader, 3, 3);
        reader.edit(Command::Custom(Edit::Newline));
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].text, "one\n two");
        reader.edit(Command::SelectAll);
        for command in [Command::Cut, Command::Paste] {
            assert!(
                !reader
                    .view
                    .command(&mut reader.ui, command, &mut Unavailable)
            );
            assert_eq!(reader.view.source().to_string(), "one\n two");
        }
        let mut clipboard = Memory("α\n\nβ".into());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Paste, &mut clipboard)
        );
        assert_eq!(reader.view.document().blocks.len(), 2);
        reader.edit(Command::Undo);
        reader.toggle();
        assert_eq!(reader.view.document().blocks[0].text, "one two");
    }

    struct Memory(String);

    impl Clipboard for Memory {
        fn read(&mut self) -> Option<String> {
            Some(self.0.clone())
        }

        fn write(&mut self, text: &str) -> bool {
            self.0 = text.into();
            true
        }
    }

    #[test]
    fn two_views_route_focus_copy_rendered_text_and_release_bindings() {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.row();
        let mut first = MarkdownView::mount(&mut ui, root, "**First**\n\n[Second](url)".into());
        let mut other = MarkdownView::mount(&mut ui, root, "Other".into());
        let size = Size {
            width: 300.,
            height: 300.,
        };
        let rect = Rect {
            size: Size {
                width: 600.,
                ..size
            },
            ..Default::default()
        };
        for view in [&mut first, &mut other] {
            view.resize(&mut ui, size);
            view.update(&mut ui).unwrap();
        }
        ui.update(rect, Duration::ZERO).unwrap();
        let mut clipboard = Memory(String::new());
        assert!(first.focus(&mut ui));
        assert!(!other.command(&mut ui, Command::SelectAll, &mut clipboard));
        assert!(first.command(&mut ui, Command::SelectAll, &mut clipboard));
        assert!(first.command(&mut ui, Command::Copy, &mut clipboard));
        assert_eq!(clipboard.0, "First\nSecond");
        let signal = ui.world.signal(0x121212ff);
        ui.world
            .bind(first.root(), TextStyle::COLOR, move |context| {
                context.read(signal)
            })
            .unwrap();
        ui.update(rect, Duration::ZERO).unwrap();
        let old = first.root();
        #[cfg(feature = "inspect")]
        let previous = syna::inspect::Graph::capture(&ui.world);
        first.unmount(&mut ui);
        #[cfg(feature = "inspect")]
        {
            assert_eq!(previous.stale(&ui.world).len(), 1);
            assert!(
                syna::inspect::Graph::capture(&ui.world)
                    .stale(&ui.world)
                    .is_empty()
            );
        }
        ui.update(rect, Duration::ZERO).unwrap();
        assert!(!ui.world.contains(old));
        assert_eq!(ui.world.binding_stats().edges, 0);
        assert_ne!(ui.input().focus(), Some(old));
        assert!(other.focus(&mut ui));
    }
}

#[test]
#[ignore = "release accessibility benchmark"]
fn phase27_profile() {
    use {core::hint::black_box, std::time::Instant};
    let blocks = std::env::var("SYNA_PROFILE_BLOCKS").map_or(1000, |value| value.parse().unwrap());
    for active in [false, true] {
        let mut reader = Reader::new("A paragraph with **formatting**.\n\n".repeat(blocks));
        reader.resize(Size {
            width: 860.,
            height: 600.,
        });
        reader.frame();
        if active {
            reader.accessibility(1.);
        }
        for case in ["idle", "animation", "scroll", "typing"] {
            if case == "typing" {
                reader.toggle();
                reader.frame();
            }
            let mut times = vec![];
            for step in 0..101 {
                let start = Instant::now();
                match case {
                    "animation" => {
                        if active {
                            black_box(reader.control_update());
                        }
                    }
                    "idle" => {
                        reader.frame();
                        if active {
                            assert!(reader.accessibility(1.).nodes.is_empty());
                        }
                    }
                    _ => {
                        if case == "scroll" {
                            reader.scroll(10.);
                        } else {
                            reader.edit(Command::Custom(if step % 2 == 0 {
                                Edit::Insert("x".into())
                            } else {
                                Edit::Backspace
                            }));
                        }
                        reader.frame();
                        if active {
                            black_box(reader.accessibility(1.));
                        }
                    }
                }
                if step > 0 {
                    times.push(start.elapsed());
                }
                reader
                    .extractor
                    .retire_through(reader.extractor.scene().epoch);
            }
            times.sort();
            println!(
                "{blocks} blocks active {active} {case} p50 {:?} p95 {:?} p99 {:?} over 8.33ms {}/100",
                times[49],
                times[94],
                times[98],
                times
                    .iter()
                    .filter(|elapsed| elapsed.as_nanos() * 120 > 1_000_000_000)
                    .count()
            );
        }
    }
}

#[test]
#[ignore = "release resize trace"]
fn phase35_resize_drag() {
    let source = (0..100_000)
        .map(|index| {
            format!(
                "Paragraph {index}. A long line of text measures wrapping and the cost of resizing a document in its allocated grid cell.\n\n"
            )
        })
        .collect::<String>();
    let mut reader = Reader::new(source);
    let mut size = Size {
        width: 720.,
        height: 720.,
    };
    reader.resize(size);
    reader.frame();
    reader.scroll(2_000_000.);
    reader.frame();
    let mut times = vec![];
    let mut layouts = vec![];
    let first = reader.view.list().key_at([0., 0.]).unwrap();
    // Start exactly at the leading row so this measures key drift independently
    // of source-position anchoring within a wrapped paragraph.
    reader.scroll(reader.view.list().row_top(first).unwrap() as f32);
    reader.frame();
    let mut drift = 0_f64;
    for step in 0..110 {
        let previous = reader.ui.layout.text_stats().unwrap().layouts;
        size.width = if step < 55 {
            720. - step as f32 * 6.
        } else {
            393. + (step - 55) as f32 * 6.
        };
        let start = std::time::Instant::now();
        reader.resize(size);
        reader.frame_at(Duration::from_micros(8333 * (step + 1)), true);
        let elapsed = start.elapsed();
        reader
            .extractor
            .retire_through(reader.extractor.scene().epoch);
        assert_eq!(reader.view.list().key_at([0., 0.]), Some(first));
        drift = drift.max(reader.view.list().row_top(first).unwrap().abs());
        if elapsed.as_nanos() * 120 > 1_000_000_000 {
            println!("missed width={} elapsed={elapsed:?}", size.width);
        }
        if step >= 10 {
            times.push(elapsed);
            layouts.push(reader.ui.layout.text_stats().unwrap().layouts - previous);
        }
    }
    times.sort_unstable();
    layouts.sort_unstable();
    println!(
        "100k drag p50 {:?} p95 {:?} p99 {:?} max {:?} over {} layouts p50 {} max {} anchor drift {drift}",
        times[49],
        times[94],
        times[98],
        times[99],
        times
            .iter()
            .filter(|time| time.as_nanos() * 120 > 1_000_000_000)
            .count(),
        layouts[49],
        layouts[99]
    );
    assert!(layouts[99] < 100);
    assert!(drift < 0.01);
}

#[test]
#[ignore = "release resize trace for individual paragraphs"]
fn phase35_resize_long_block() {
    for words in [1200, 13108] {
        let mut reader = Reader::new("word ".repeat(words));
        let mut size = Size {
            width: 510.,
            height: 420.,
        };
        reader.resize(size);
        reader.frame();
        reader.scroll(680.);
        reader.frame();
        let initial = reader.offset();
        let mut times = Vec::new();
        let mut shapes = 0;
        let mut layouts = 0;
        for step in 0..110 {
            let previous = reader.ui.layout.text_stats().unwrap();
            let phase = step % 10;
            size.width = 510. - 38. * (phase + 1).min(9 - phase) as f32;
            let start = std::time::Instant::now();
            reader.resize(size);
            reader.frame_at(Duration::from_micros(8333 * (step + 1)), true);
            let elapsed = start.elapsed();
            reader
                .extractor
                .retire_through(reader.extractor.scene().epoch);
            if step >= 10 {
                times.push(elapsed);
                let current = reader.ui.layout.text_stats().unwrap();
                shapes += current.shapes - previous.shapes;
                layouts += current.layouts - previous.layouts;
            }
            if phase == 9 {
                assert!(
                    (reader.offset() - initial).abs() < 1.,
                    "{}",
                    reader.offset()
                );
            }
        }
        assert_eq!(shapes, 0, "resizing evicted the wrapped paragraph");
        times.sort_unstable();
        println!(
            "{} bytes p50 {:?} p95 {:?} p99 {:?} max {:?} over {} shapes {shapes} layouts {layouts}",
            words * 5,
            times[49],
            times[94],
            times[98],
            times[99],
            times
                .iter()
                .filter(|time| time.as_nanos() * 120 > 1_000_000_000)
                .count()
        );
    }
}

#[test]
#[ignore = "release idle resize trace"]
fn phase35_resize_idle() {
    let source = (0..10000)
        .map(|index| {
            format!(
                "Paragraph {index}. Text wraps differently after resizing the window and takes time to shape.\n\n"
            )
        })
        .collect();
    let mut reader = Reader::new(source);
    reader.resize(Size {
        width: 720.,
        height: 420.,
    });
    reader.frame_at(Duration::ZERO, true);
    reader.resize(Size {
        width: 420.,
        height: 420.,
    });
    let paced = std::env::var_os("SYNA_PROFILE_PACED").is_some();
    let mut now = Duration::from_millis(10);
    let mut times = Vec::new();
    if paced {
        std::thread::sleep(Duration::from_secs(1));
        println!("begin refinement");
    }
    loop {
        let start = std::time::Instant::now();
        let (_, stats) = reader.frame_at(now, true);
        times.push(start.elapsed());
        reader
            .extractor
            .retire_through(reader.extractor.scene().epoch);
        let Some(next) = stats.next_deadline else {
            break;
        };
        assert!(next > now && times.len() < 2000);
        if paced {
            std::thread::sleep((next - now).saturating_sub(start.elapsed()));
            now += start.elapsed();
        } else {
            now = next;
        }
    }
    assert!(!reader.view.list().pending_measurements());
    if paced {
        println!("end refinement");
        std::thread::sleep(Duration::from_secs(1));
    }
    times.sort_unstable();
    println!(
        "idle frames {} clock {now:?} total {:?} p99 {:?} max {:?}",
        times.len(),
        times.iter().sum::<Duration>(),
        times[(times.len() * 99).div_ceil(100) - 1],
        times.last().unwrap()
    );
}
