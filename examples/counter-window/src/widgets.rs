pub mod animation;
use std::{sync::Arc, time::Duration};
use syna_core::{Background, FrameStats, Label, PaintStyle, Rect, Signal, Size, TextStyle};
use syna_extract::Extractor;
use syna_input::Event;
use syna_scene::Transaction;
use syna_text::Text;
use syna_widgets::{
    Action, Align, Button, ButtonStyle, Flex, FlexItem, Insets, Justify, LayoutStyle, Ui,
};

pub struct WidgetCounter {
    ui: Ui,
    root: syna_widgets::Container,
    #[cfg(test)]
    column: syna_widgets::Column,
    increment: Button,
    reset: Button,
    count: Signal<u64>,
    pub extractor: Extractor,
}
impl Default for WidgetCounter {
    fn default() -> Self {
        let mut ui = Ui::default();
        ui.reduced_motion = true;
        let fonts: [Arc<[u8]>; 2] = [
            epaint_default_fonts::HACK_REGULAR.into(),
            dejavu::sans::regular().into(),
        ];
        ui.layout
            .set_text(Text::new(fonts, 2 * 1024 * 1024).unwrap(), 1.);
        let background = ui.world.spawn();
        ui.world
            .set(
                background,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0x10161eff,
                },
            )
            .unwrap();
        let root = ui.container(Flex {
            padding: Insets::all(16.),
            align: Align::Center,
            justify: Justify::Center,
            ..Default::default()
        });
        let column = root.child(
            &mut ui,
            Flex {
                gap: 16.,
                ..Default::default()
            },
        );
        let heading = column.label(&mut ui, "SYNA  /  COUNTER");
        ui.world
            .set(heading.0, TextStyle::COLOR, 0x70e2ccff)
            .unwrap();
        let count = ui.world.signal(0u64);
        let label = column.label(&mut ui, "");
        label.reveal_on_change(&mut ui);
        ui.world.set(label.0, TextStyle::SIZE, 28.).unwrap();
        ui.world.set(label.0, TextStyle::COLOR, 0xf4f7ffff).unwrap();
        ui.world
            .bind(label.0, Label::TEXT, move |context| {
                Ok(format!("Count: {}", context.read(count)?))
            })
            .unwrap();
        let actions = column.row(&mut ui, 12.);
        let increment = actions.button(&mut ui, "Increment");
        let reset = actions.button(&mut ui, "Reset");
        for button in [increment, reset] {
            ui.world
                .set(
                    button.0,
                    LayoutStyle::ITEM,
                    FlexItem {
                        basis: Some(180.),
                        min: Size {
                            width: 0.,
                            height: 48.,
                        },
                        grow: 1.,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        ui.world
            .bind(reset.0, ButtonStyle::ENABLED, move |context| {
                Ok(context.read(count)? != 0)
            })
            .unwrap();
        // Resolve bound text before the host creates its first window.
        ui.world.commit().unwrap();
        Self {
            ui,
            root,
            #[cfg(test)]
            column,
            increment,
            reset,
            count,
            extractor: Extractor::default(),
        }
    }
}
impl WidgetCounter {
    pub fn live(reduced_motion: bool) -> Self {
        let mut counter = Self::default();
        counter.ui.reduced_motion = reduced_motion;
        counter
    }
    pub fn window_size(&mut self) -> syna_core::WindowSize {
        self.ui
            .layout
            .window_size(&self.ui.world, self.root.0)
            .unwrap()
            .with_preferred(Size {
                width: crate::WIDTH as f32,
                height: crate::HEIGHT as f32,
            })
    }

    pub fn count(&self) -> u64 {
        *self.ui.world.signal_value(self.count).unwrap()
    }
    pub fn input(&mut self, event: &Event) {
        if let Some(Action::Activate(button)) = self.ui.dispatch(event) {
            let next = if button == self.increment {
                self.count() + 1
            } else if button == self.reset {
                0
            } else {
                return;
            };
            self.ui.world.set_signal(self.count, next).unwrap();
        }
    }
    pub fn update(&mut self, width: f32, height: f32) -> (FrameStats, Option<Transaction>) {
        self.update_at(width, height, Duration::ZERO)
    }
    pub fn update_at(
        &mut self,
        width: f32,
        height: f32,
        now: Duration,
    ) -> (FrameStats, Option<Transaction>) {
        let size = Size { width, height };
        let stats = self
            .ui
            .update(
                Rect {
                    size,
                    ..Default::default()
                },
                now,
            )
            .unwrap();
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        (stats, transaction)
    }
}

/// Check the initial background, both button faces and count glyphs.
pub fn check_startup(data: &[u8], width: u32, scale: f32) {
    let pixel = |x: usize, y: usize| {
        &data[((y as f32 * scale) as usize * width as usize + (x as f32 * scale) as usize) * 4..]
            [..4]
    };
    assert_eq!(pixel(0, 0), [16, 22, 30, 255]);
    assert_eq!(pixel(170, 225), [39, 72, 118, 255]);
    assert_eq!(pixel(335, 225), [32, 44, 59, 255]);
    assert!((141..186).any(|y| (134..275).any(|x| pixel(x, y)[0] > 160)));
}

pub fn replay(gpu: bool) -> Result<(), String> {
    use crate::{HEIGHT, WIDTH, input};
    let mut counter = WidgetCounter::default();
    let mut scene = syna_scene::Scene::default();
    let mut renderer = if gpu {
        Some(syna_wgpu::Gpu::offscreen(WIDTH, HEIGHT)?)
    } else {
        None
    };
    println!(
        "step,input,count,changed,text,measure,arrange,hit,paint,semantics,extract,visual_ops"
    );
    let trace = input::widget_trace(1.);
    for (step, sample) in std::iter::once(None)
        .chain(trace.iter().map(Some))
        .enumerate()
    {
        let mut description = String::from("startup");
        if let Some((event, expected)) = sample {
            counter.input(event);
            assert_eq!(counter.count(), *expected, "{event:?}");
            description = format!("{:?}", event.input);
        }
        let (stats, transaction) = counter.update(WIDTH as f32, HEIGHT as f32);
        let reset = counter.ui.semantics(counter.reset.0).unwrap();
        assert_eq!(reset.enabled, counter.count() != 0);
        assert_eq!(reset.action.is_some(), reset.enabled);
        let [text, measure, arrange, hit, paint, semantics, extract] = stats.passes;
        let changed = stats.changed.len();
        let visual_ops = transaction.as_ref().map_or(0, |journal| {
            journal
                .ops
                .iter()
                .filter(|op| {
                    matches!(
                        op,
                        syna_scene::Op::Create(..)
                            | syna_scene::Op::Set(..)
                            | syna_scene::Op::Destroy(..)
                    )
                })
                .count()
        });
        println!(
            "{step},\"{description}\",{},{changed},{text},{measure},{arrange},{hit},{paint},{semantics},{extract},{visual_ops}",
            counter.count()
        );
        let Some(journal) = transaction else { continue };
        let damage = scene.apply(&journal).unwrap();
        assert_eq!(&scene, counter.extractor.scene());
        let cpu = syna_render::cpu_frame(&scene, WIDTH as u16, HEIGHT as u16);
        let pixels = cpu.data_as_u8_slice();
        if step == 0 {
            check_startup(pixels, WIDTH, 1.);
        }
        for button in [counter.increment, counter.reset] {
            let bounds = counter
                .ui
                .layout
                .paint_geometry(&counter.ui.world, button.0)
                .unwrap()
                .in_window(None)
                .bounds;
            let offset = (bounds.y.round() as usize * 640 + bounds.x.round() as usize) * 4;
            assert_eq!(
                pixels[offset..offset + 4] == [112, 226, 204, 255],
                counter.ui.semantics(button.0).unwrap().focused
            );
        }
        if let Some(renderer) = &mut renderer {
            renderer.draw(&scene, Some(&damage))?;
            let retained = renderer.readback()?;
            renderer.draw(&scene, None)?;
            let full = renderer.readback()?;
            let difference = retained
                .iter()
                .zip(full)
                .map(|(left, right)| left.abs_diff(right))
                .max()
                .unwrap();
            // Independent Metal rasterizations can round glyph coverage differently.
            assert!(
                difference <= 1,
                "retained frame mismatch at step {step}, max difference {difference}"
            );
            for y in [212, 225] {
                for x in [134, 155, 326, 340] {
                    let offset = (y * 640 + x) * 4;
                    assert_eq!(&retained[offset..offset + 4], &pixels[offset..offset + 4]);
                }
            }
        }
        if std::env::args().nth(1).as_deref() == Some("--record") && matches!(step, 0 | 15) {
            std::fs::write(
                format!("target/widgets-{step}.png"),
                cpu.into_png().unwrap(),
            )
            .map_err(|error| error.to_string())?;
        }
        counter.extractor.retire_through(scene.epoch - 1);
    }
    Ok(())
}

#[test]
fn widget_cpu_trace() {
    replay(false).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HEIGHT, WIDTH, input};
    use syna_extract::VisualRole;
    use syna_widgets::Role;

    #[test]
    fn focus_and_identity_survive_increment_and_reset_clears_disabled_focus() {
        let mut counter = WidgetCounter::default();
        counter.update(WIDTH as f32, HEIGHT as f32);
        let increment = counter.increment.0;
        let reset = counter.reset.0;
        let label = counter.ui.world.children(counter.column.0).nth(1).unwrap();
        let visual = counter.extractor.id(reset, VisualRole::Background).unwrap();
        assert_eq!(counter.ui.semantics(label).unwrap().role, Role::Label);
        assert_eq!(counter.ui.semantics(increment).unwrap().name, "Increment");
        assert_eq!(counter.ui.semantics(reset).unwrap().name, "Reset");
        for (event, expected) in input::widget_trace(2.) {
            let previous = counter.count();
            counter.input(&event);
            let (_, transaction) = counter.update(WIDTH as f32, HEIGHT as f32);
            assert_eq!(counter.count(), expected);
            assert_eq!(
                counter.ui.semantics(label).unwrap().name,
                format!("Count: {expected}")
            );
            assert_eq!(
                counter.extractor.id(reset, VisualRole::Background),
                Some(visual)
            );
            if expected > previous {
                assert!(counter.ui.semantics(increment).unwrap().focused);
                assert_eq!(
                    counter.ui.semantics(reset).unwrap().action,
                    Some(Action::Activate(counter.reset))
                );
            } else if expected < previous {
                assert_eq!(counter.ui.input().focus(), None);
                assert_eq!(counter.ui.semantics(reset).unwrap().action, None);
            }
            if matches!(event.input, syna_input::Input::Key { repeat: true, .. }) {
                assert!(transaction.is_none());
            }
        }
    }

    #[test]
    fn removing_captured_column_releases_bindings_input_and_visuals() {
        let mut counter = WidgetCounter::default();
        counter.update(WIDTH as f32, HEIGHT as f32);
        let (press, _) = input::widget_trace(1.).remove(4);
        counter.input(&press);
        counter.update(WIDTH as f32, HEIGHT as f32);
        assert_eq!(counter.ui.input().capture(0), Some(counter.increment.0));
        assert_eq!(
            counter
                .ui
                .world
                .binding_links(counter.count.node())
                .unwrap()
                .subscribers
                .len(),
            2
        );
        let mut scene = counter.extractor.scene().clone();
        assert!(counter.ui.world.despawn(counter.column.0));
        let bounds = Rect {
            size: Size {
                width: WIDTH as f32,
                height: HEIGHT as f32,
            },
            ..Default::default()
        };
        let stats = counter.ui.update(bounds, Duration::ZERO).unwrap();
        let delta = counter
            .extractor
            .extract(&counter.ui.world, &counter.ui.layout, &stats)
            .unwrap()
            .unwrap();
        scene.apply(&delta).unwrap();
        assert_eq!(&scene, counter.extractor.scene());
        assert_eq!(scene.items().len(), 1);
        assert_eq!(counter.ui.input().focus(), None);
        assert_eq!(counter.ui.input().capture(0), None);
        assert_eq!(counter.ui.input().hovered(), None);
        assert!(counter.ui.semantics(counter.reset.0).is_none());
        assert!(
            counter
                .ui
                .world
                .binding_links(counter.count.node())
                .unwrap()
                .subscribers
                .is_empty()
        );
        counter.ui.world.set_signal(counter.count, 42).unwrap();
        assert!(
            counter
                .ui
                .update(bounds, Duration::ZERO)
                .unwrap()
                .changed
                .is_empty()
        );
    }
}

/// Replay deterministic resizes and property edits against independently built trees.
pub fn resize_trace() {
    use syna_input::{Input, PointerChange};
    let mut counter = WidgetCounter::default();
    let mut seed = 0x5a17_u32;
    let (mut width, mut height, mut count, mut gap) = (640., 360., 0, 12.);
    println!(
        "step,width,height,count,gap,arranged,measured,cache_hits,text_layouts,arrangement_batches"
    );
    for step in 0..64 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        match step % 4 {
            0 => {
                width = [0., 85.5, 179.75, 264., 389.5, 640., 1100., 308.25][step / 4 % 8];
                height = if step == 0 {
                    0.
                } else {
                    (seed % 260 + 110) as f32
                };
            }
            1 => count = (seed % 12345) as u64,
            2 => gap = (seed % 41) as f32 * 0.5,
            _ => {}
        }
        let configure = |app: &mut WidgetCounter| {
            let row = app.ui.world.parent(app.increment.0).unwrap();
            app.ui
                .world
                .set(
                    row,
                    LayoutStyle::CONTAINER,
                    Flex {
                        axis: syna_widgets::Axis::Row,
                        gap,
                        ..Default::default()
                    },
                )
                .unwrap();
            app.ui.world.set_signal(app.count, count).unwrap();
        };
        let mut fresh = WidgetCounter::default();
        configure(&mut fresh);
        configure(&mut counter);
        let before = counter.ui.layout.text_stats().unwrap().layouts;
        let (stats, _) = counter.update(width, height);
        let layouts = counter.ui.layout.text_stats().unwrap().layouts - before;
        fresh.update(width, height);
        assert!(stats.arrangement_batches <= 1);
        if step % 4 == 3 {
            assert_eq!((stats.arranged, layouts), (0, 0));
        }
        println!(
            "{step},{width},{height},{count},{gap},{},{},{},{layouts},{}",
            stats.arranged, stats.measured, stats.cache_hits, stats.arrangement_batches
        );
        for (left, right) in counter
            .ui
            .world
            .traversal()
            .preorder()
            .iter()
            .zip(fresh.ui.world.traversal().preorder())
        {
            assert_eq!(
                counter.ui.layout.geometry(left.entity),
                fresh.ui.layout.geometry(right.entity),
                "step {step} {left:?}"
            );
        }
        let visuals = |app: &WidgetCounter| {
            app.extractor
                .scene()
                .items()
                .into_iter()
                .map(|item| {
                    (
                        item.bounds,
                        item.clip,
                        item.visual.color,
                        item.visual.paint.clone(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(visuals(&counter), visuals(&fresh), "step {step}");
        for button in [counter.increment, counter.reset] {
            let (bounds, clip) = counter.ui.layout.geometry(button.0).unwrap();
            let Some(region) = bounds.intersect(clip) else {
                continue;
            };
            for x in [
                region.x,
                region.x + region.size.width / 2.,
                region.x + region.size.width,
            ] {
                let event = Event {
                    input: Input::Pointer {
                        id: 0,
                        position: [x, region.y + region.size.height / 2.],
                        change: PointerChange::Move,
                    },
                    at: Duration::ZERO,
                    modifiers: Default::default(),
                };
                let hit = |app: &mut WidgetCounter| {
                    app.ui.dispatch(&event);
                    app.ui
                        .input()
                        .hovered()
                        .map(|target| app.ui.semantics(target).unwrap().name.clone())
                };
                assert_eq!(hit(&mut counter), hit(&mut fresh), "step {step}");
            }
        }
        // Keep the next step independent of cursor placement.
        counter.ui.dispatch(&Event {
            input: Input::Pointer {
                id: 0,
                position: [0., 0.],
                change: PointerChange::Cancel,
            },
            at: Duration::ZERO,
            modifiers: Default::default(),
        });
    }
}
#[test]
fn incremental_layout_matches_fresh() {
    resize_trace();
}

/// Check clipped layout and scaled physical render targets at non-integral widths.
pub fn scaled_frames(gpu: bool) -> Result<(), String> {
    let mut counter = WidgetCounter::default();
    let mut renderer = if gpu {
        Some(syna_wgpu::Gpu::offscreen(640, 360)?)
    } else {
        None
    };
    for (width, height, scale) in [
        (640, 360, 1.),
        (301, 420, 1.25),
        (437, 511, 1.5),
        (1440, 840, 2.),
    ] {
        counter.update(width as f32 / scale, height as f32 / scale);
        let scene = counter.extractor.scene();
        let image = syna_render::cpu_frame_scaled(scene, width as u16, height as u16, scale);
        let cpu = image.data_as_u8_slice();
        let readback = if let Some(renderer) = &mut renderer {
            renderer.resize(width, height);
            renderer.draw_scaled(scene, None, scale)?;
            Some(renderer.readback()?)
        } else {
            None
        };
        for (button, expected) in [
            (counter.increment, [39, 72, 118, 255]),
            (counter.reset, [32, 44, 59, 255]),
        ] {
            let (bounds, clip) = counter.ui.layout.geometry(button.0).unwrap();
            let rect = syna_render::raster_rect(bounds.intersect(clip).unwrap(), scale);
            let x = rect.x0 as usize;
            let y = rect.y0 as usize + 1;
            let offset = (y * width as usize + x) * 4;
            assert_eq!(cpu[offset..offset + 4], expected);
            assert_eq!(cpu[offset - 4..offset], [16, 22, 30, 255]);
            if let Some(data) = &readback {
                assert_eq!(data[offset - 4..offset + 4], cpu[offset - 4..offset + 4]);
            }
        }
    }
    Ok(())
}
#[test]
fn physical_frames_match_fractional_layout() {
    scaled_frames(false).unwrap();
}

#[test]
fn wrapped_label_remeasures_at_row_width() {
    let mut counter = WidgetCounter::default();
    let row = counter.ui.world.parent(counter.increment.0).unwrap();
    let label = syna_widgets::Container(row).label(&mut counter.ui, "one two three four five");
    counter.update(700., 480.);
    let lines = |app: &WidgetCounter| {
        app.ui
            .layout
            .label(label.0)
            .unwrap()
            .paragraph
            .as_ref()
            .unwrap()
            .lines
            .len()
    };
    let wide = lines(&counter);
    counter.update(320., 480.);
    assert!(lines(&counter) > wide);
    counter.update(700., 480.);
    assert_eq!(lines(&counter), wide);
}

#[test]
fn negotiated_minimum_fits_labels_and_survives_undersized_surfaces() {
    let mut counter = WidgetCounter::default();
    let initial = counter.window_size();
    assert_eq!(
        initial.preferred,
        Size {
            width: 640.,
            height: 360.
        }
    );
    let bounds = crate::ClientBounds::new(initial);
    assert_eq!(bounds.max, None);
    let width = bounds.min.width as f32;
    let height = bounds.min.height as f32;
    assert!(width < 640. && height < 360.);
    for (actual_width, actual_height) in [(width, height), (1., 1.), (width, height)] {
        counter.update(actual_width, actual_height);
        assert_eq!(counter.window_size(), initial);
        if actual_width == 1. {
            continue;
        }
        for (entity, _) in counter.ui.world.iter::<Label>() {
            let label = counter.ui.layout.label(entity).unwrap();
            assert_eq!(
                label.paragraph.as_ref().unwrap().lines.len(),
                1,
                "{}",
                label.accessible_name
            );
            assert!(
                label.bounds.size.width <= label.clip.size.width + 0.001,
                "{}",
                label.accessible_name
            );
            assert!(
                label.bounds.size.height <= label.clip.size.height + 0.001,
                "{}",
                label.accessible_name
            );
        }
        for button in [counter.increment, counter.reset] {
            let (rect, clip) = counter.ui.layout.geometry(button.0).unwrap();
            assert_eq!(rect, clip);
            assert!(rect.size.height >= 48.);
        }
    }
}

#[test]
fn window_limits_follow_content_font_padding_and_root_overrides() {
    let mut counter = WidgetCounter::default();
    let initial = counter.window_size();
    counter
        .ui
        .world
        .set_signal(counter.count, 123456789012345)
        .unwrap();
    counter.update(640., 360.);
    let long = counter.window_size();
    assert!(long.minimum.width > initial.minimum.width);
    counter.ui.world.set_signal(counter.count, 0).unwrap();
    counter.update(640., 360.);
    assert_eq!(counter.window_size(), initial);
    let heading = counter.ui.world.children(counter.column.0).next().unwrap();
    counter.ui.world.set(heading, TextStyle::SIZE, 28.).unwrap();
    counter.update(640., 360.);
    let large = counter.window_size();
    assert!(large.minimum.height > initial.minimum.height);
    let mut root = counter
        .ui
        .world
        .resolve(counter.root.0, LayoutStyle::CONTAINER)
        .unwrap()
        .value;
    root.padding = Insets::all(24.);
    counter
        .ui
        .world
        .set(counter.root.0, LayoutStyle::CONTAINER, root)
        .unwrap();
    counter.update(640., 360.);
    let padded = counter.window_size();
    assert_eq!(padded.minimum.width, large.minimum.width + 16.);
    let min = Size {
        width: 450.,
        height: 220.,
    };
    let max = Size {
        width: 510.,
        height: 300.,
    };
    counter
        .ui
        .world
        .set(
            counter.root.0,
            LayoutStyle::ITEM,
            FlexItem {
                min,
                max,
                ..Default::default()
            },
        )
        .unwrap();
    counter.update(640., 360.);
    let capped = counter.window_size();
    assert_eq!(
        (capped.minimum, capped.preferred, capped.maximum),
        (min, max, max)
    );
    let attributes = crate::ClientBounds::new(capped).attributes(capped.preferred);
    assert_eq!(
        attributes.min_inner_size,
        Some(winit::dpi::LogicalSize::new(450., 220.).into())
    );
    assert_eq!(
        attributes.max_inner_size,
        Some(winit::dpi::LogicalSize::new(510., 300.).into())
    );
    counter
        .ui
        .world
        .clear(counter.root.0, LayoutStyle::ITEM)
        .unwrap();
    counter.update(640., 360.);
    assert_eq!(counter.window_size(), padded);
}
