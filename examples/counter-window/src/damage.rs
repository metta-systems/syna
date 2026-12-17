//! Replay damage through a retained image and compare every pixel with a full redraw.
use syna::{
    render::cpu_frame_scaled,
    scene::{Error, Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual},
    wgpu::Gpu,
};

pub fn replay(mut gpu: Option<Gpu>) -> Result<(), String> {
    let mut ids = Ids::default();
    let lower = ids.allocate();
    let upper = ids.allocate();
    let bounds = Rect {
        x: 2.25,
        y: 1.75,
        size: Size {
            width: 24.,
            height: 18.,
        },
    };
    let mut back = Visual {
        bounds,
        clip: bounds,
        parent: None,
        order: 0,
        translation: [0., 0.],
        paint: Paint::Solid,
        color: 0x112233ff,
    };
    let mut front = Visual {
        order: 1,
        translation: [9., 6.],
        color: 0xaa4433ff,
        ..back.clone()
    };
    let mut producer = Scene::default();
    let mut consumer = Scene::default();
    let mut width = 64;
    let height = 48;
    let mut scale = 1.25;
    for epoch in 1..=9 {
        let ops = match epoch {
            1 => vec![
                Op::Create(lower, back.clone()),
                Op::Create(upper, front.clone()),
            ],
            2 => {
                back.color = 0x44aaccff;
                vec![Op::Set(lower, back.clone())]
            }
            3 => {
                front.translation = [-5., 0.5];
                vec![Op::Set(upper, front.clone())]
            }
            4 => {
                front.clip.size.width = 12.25;
                vec![Op::Set(upper, front.clone())]
            }
            5 => vec![Op::Destroy(upper)],
            6 => {
                width = 80;
                if let Some(renderer) = &mut gpu {
                    renderer.resize(width, height);
                }
                vec![]
            }
            7 => {
                scale = 1.5;
                vec![]
            }
            8 => {
                back.translation = [2.5, 3.];
                vec![Op::Set(lower, back.clone())]
            }
            9 => vec![Op::Destroy(lower)],
            _ => unreachable!(),
        };
        let mut delta = Transaction {
            epoch,
            base: Some(epoch - 1),
            ops,
        };
        producer.apply(&delta).unwrap();
        let damage = if epoch == 8 {
            let previous = consumer.clone();
            delta.ops.push(Op::Destroy(upper));
            assert_eq!(consumer.apply(&delta), Err(Error::Visual));
            assert_eq!(consumer, previous);
            consumer.apply(&producer.snapshot()).unwrap()
        } else {
            consumer.apply(&delta).unwrap()
        };
        assert_eq!(consumer, producer);
        let cpu = cpu_frame_scaled(&consumer, width as u16, height as u16, scale);
        let pixels = cpu.data_as_u8_slice();
        // Independent solid-rectangle reference, in painter order.
        let mut expected = vec![0; pixels.len()];
        for visual in [&back, &front].into_iter().take(if epoch < 5 {
            2
        } else if epoch < 9 {
            1
        } else {
            0
        }) {
            let [x, y] = visual.translation;
            let clip = visual.clip;
            let left = ((clip.x + x) * scale).round() as u32;
            let top = ((clip.y + y) * scale).round() as u32;
            let right = ((clip.x + x + clip.size.width) * scale).round() as u32;
            let bottom = ((clip.y + y + clip.size.height) * scale).round() as u32;
            for row in top..bottom.min(height) {
                for column in left..right.min(width) {
                    let offset = ((row * width + column) * 4) as usize;
                    expected[offset..offset + 4].copy_from_slice(&visual.color.to_be_bytes());
                }
            }
        }
        assert!(pixels == expected, "CPU clip mismatch at epoch {epoch}");
        if let Some(renderer) = &mut gpu {
            renderer.draw_scaled(&consumer, Some(&damage), scale)?;
            let retained = renderer.readback()?;
            renderer.draw_scaled(&producer, None, scale)?;
            let full = renderer.readback()?;
            assert!(retained == full, "retained GPU mismatch at epoch {epoch}");
            // Metal may store nonzero RGB under zero alpha. Compare visible
            // colors and every alpha byte with the premultiplied CPU image.
            for (index, (gpu_pixel, cpu_pixel)) in full
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pixels.as_chunks::<4>().0)
                .enumerate()
            {
                if gpu_pixel[3] != 0 || cpu_pixel[3] != 0 {
                    assert_eq!(gpu_pixel, cpu_pixel, "epoch {epoch}, pixel {index}");
                }
            }
        }
    }
    Ok(())
}

#[test]
fn clipped_overlaps_motion_removal_and_snapshot_recovery() {
    replay(None).unwrap();
}
