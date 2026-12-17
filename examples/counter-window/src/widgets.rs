use std::{sync::Arc, time::Duration};
use syna_core::{Background, FrameStats, Label, PaintStyle, Rect, Signal, Size, TextStyle};
use syna_extract::Extractor;
use syna_input::Event;
use syna_scene::Transaction;
use syna_text::Text;
use syna_widgets::{Action, Button, ButtonStyle, Column, Ui};

pub struct WidgetCounter {
    ui: Ui,
    column: Column,
    increment: Button,
    reset: Button,
    count: Signal<u64>,
    pub extractor: Extractor,
}
impl Default for WidgetCounter {
    fn default() -> Self {
        let mut ui = Ui::default();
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
        let column = ui.column();
        let heading = column.label(&mut ui, "SYNA  /  COUNTER");
        ui.world
            .set(heading.0, TextStyle::COLOR, 0x70e2ccff)
            .unwrap();
        ui.world
            .set(heading.0, PaintStyle::TRANSLATION, [0., 20.])
            .unwrap();
        let count = ui.world.signal(0u64);
        let label = column.label(&mut ui, "");
        ui.world.set(label.0, TextStyle::SIZE, 28.).unwrap();
        ui.world.set(label.0, TextStyle::COLOR, 0xf4f7ffff).unwrap();
        ui.world
            .bind(label.0, Label::TEXT, move |context| {
                Ok(format!("Count: {}", context.read(count)?))
            })
            .unwrap();
        let increment = column.button(&mut ui, "Increment");
        let reset = column.button(&mut ui, "Reset");
        ui.world
            .bind(reset.0, ButtonStyle::ENABLED, move |context| {
                Ok(context.read(count)? != 0)
            })
            .unwrap();
        Self {
            ui,
            column,
            increment,
            reset,
            count,
            extractor: Extractor::default(),
        }
    }
}
impl WidgetCounter {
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
    pub fn update(&mut self, width: u32, height: u32) -> (FrameStats, Option<Transaction>) {
        let size = Size {
            width: width as f32,
            height: height as f32,
        };
        let width = (size.width - 32.).clamp(1., 256.);
        let bounds = Rect {
            x: ((size.width - width) / 2.).floor(),
            y: ((size.height - 224.) / 2.).floor().max(0.),
            size: Size {
                width,
                height: 224.,
            },
        };
        self.column.arrange(&mut self.ui, bounds, 56.);
        let stats = self
            .ui
            .update(
                Rect {
                    size,
                    ..Default::default()
                },
                Duration::ZERO,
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
pub fn check_startup(data: &[u8]) {
    let pixel = |x: usize, y: usize| &data[(y * 640 + x) * 4..][..4];
    assert_eq!(pixel(0, 0), [16, 22, 30, 255]);
    assert_eq!(pixel(400, 200), [39, 72, 118, 255]);
    assert_eq!(pixel(400, 260), [32, 44, 59, 255]);
    assert!((124..163).any(|y| (192..315).any(|x| pixel(x, y)[0] > 160)));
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
        let (stats, transaction) = counter.update(WIDTH, HEIGHT);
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
            check_startup(pixels);
        }
        for (button, y) in [(counter.increment, 180), (counter.reset, 236)] {
            let offset = (y * 640 + 192) * 4;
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
            for y in [180, 200, 236, 250] {
                for x in [192, 400] {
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
        counter.update(WIDTH, HEIGHT);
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
            let (_, transaction) = counter.update(WIDTH, HEIGHT);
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
        counter.update(WIDTH, HEIGHT);
        let (press, _) = input::widget_trace(1.).remove(4);
        counter.input(&press);
        counter.update(WIDTH, HEIGHT);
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
