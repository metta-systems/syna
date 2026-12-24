//! Private, ordered transfer. Only a complete transaction reaches Scene::apply.
use {
    alloc::{sync::Arc, vec::IntoIter},
    syna_scene::{
        Glyph, Layer, Op, Paint, PathEl, Shape, Transaction, VectorImage, VectorOp, Visual,
    },
};

pub(super) struct Chunk {
    pub journal: Transaction,
    pub total_ops: usize,
    pub last: bool,
    // A split payload always travels as the only operation in its chunk.
    remaining: usize,
}

impl Chunk {
    pub fn whole(journal: Transaction) -> Self {
        Self {
            total_ops: journal.ops.len(),
            journal,
            last: true,
            remaining: 0,
        }
    }
}

pub(super) struct Transfer {
    pub bytes: usize,
    base: Option<u64>,
    epoch: u64,
    total_ops: usize,
    ops: IntoIter<Op>,
    offset: usize,
}

impl Transfer {
    pub fn new(journal: Transaction) -> Self {
        Self {
            bytes: journal.bytes(),
            base: journal.base,
            epoch: journal.epoch,
            total_ops: journal.ops.len(),
            ops: journal.ops.into_iter(),
            offset: 0,
        }
    }

    pub fn minimum(journal: &Transaction) -> usize {
        let header = size_of::<Transaction>();
        if journal.ops.is_empty() {
            return header;
        }
        let element = journal
            .ops
            .iter()
            .map(|op| match op {
                Op::Create(_, visual) | Op::Set(_, visual) => match &visual.paint {
                    Paint::Vector(_) => size_of::<VectorImage>() + size_of::<VectorOp>(),
                    Paint::Group(_) => size_of::<syna_scene::Group>(),
                    paint @ (Paint::Layer(_) | Paint::Clip(_)) => {
                        let header = rich_header(paint);
                        header
                            + if paint.extra_bytes() > header {
                                size_of::<PathEl>()
                            } else {
                                0
                            }
                    }
                    Paint::Image { pixels, .. } if !pixels.is_empty() => 1,
                    Paint::Glyphs { glyphs, .. } if !glyphs.is_empty() => size_of::<Glyph>(),
                    _ => 0,
                },
                Op::Load(_, bytes) if !bytes.is_empty() => 1,
                Op::Motion(_, motion) => motion.bytes(),
                _ => 0,
            })
            .max()
            .unwrap_or_default();
        header + size_of::<Op>() + element
    }

    pub fn finished(&self) -> bool {
        self.ops.len() == 0
    }

    pub fn next(&mut self, limit: usize) -> Chunk {
        let mut available = limit - size_of::<Transaction>();
        let count = self
            .ops
            .as_slice()
            .iter()
            .take_while(|op| {
                if op.bytes() > available {
                    return false;
                }
                available -= op.bytes();
                true
            })
            .count();
        let mut remaining = 0;
        let ops = if count > 0 || self.ops.len() == 0 {
            let mut batch = Vec::with_capacity(count);
            batch.extend(self.ops.by_ref().take(count));
            batch
        } else {
            let mut op = self.ops.as_slice()[0].clone();
            let space = available - size_of::<Op>();
            remaining = match &mut op {
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Image { pixels: data, .. },
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Image { pixels: data, .. },
                        ..
                    },
                )
                | Op::Load(_, data) => split(data, &mut self.offset, space),
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Glyphs { glyphs, .. },
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Glyphs { glyphs, .. },
                        ..
                    },
                ) => split(glyphs, &mut self.offset, space),
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Vector(image),
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Vector(image),
                        ..
                    },
                ) => split(
                    &mut Arc::make_mut(image).commands,
                    &mut self.offset,
                    space - size_of::<VectorImage>(),
                ),
                Op::Create(_, visual) | Op::Set(_, visual) => {
                    let header = rich_header(&visual.paint);
                    split(
                        visual.paint.path_mut().unwrap(),
                        &mut self.offset,
                        space - header,
                    )
                }
                _ => unreachable!("a fixed-size op fits the minimum transfer budget"),
            };
            if remaining == 0 {
                self.ops.next();
                self.offset = 0;
            }
            vec![op]
        };
        let journal = Transaction {
            base: self.base,
            epoch: self.epoch,
            ops,
        };
        debug_assert!(journal.bytes() <= limit);
        Chunk {
            journal,
            total_ops: self.total_ops,
            last: self.ops.len() == 0,
            remaining,
        }
    }
}

fn rich_header(paint: &Paint) -> usize {
    match paint {
        Paint::Layer(_) => size_of::<Layer>(),
        Paint::Clip(_) => size_of::<Shape>(),
        _ => unreachable!(),
    }
}

fn split<T: Copy>(data: &mut Arc<[T]>, offset: &mut usize, space: usize) -> usize {
    let end = (*offset + space / size_of::<T>()).min(data.len());
    let remaining = data.len() - end;
    *data = Arc::from(&data[*offset..end]);
    *offset = end;
    remaining
}

#[derive(Default)]
pub(super) struct Assembly {
    ops: Vec<Op>,
    bytes: Vec<u8>,
    glyphs: Vec<Glyph>,
    path: Vec<PathEl>,
    commands: Vec<VectorOp>,
}

impl Assembly {
    pub fn push(&mut self, mut chunk: Chunk) -> Option<Transaction> {
        if chunk.last
            && self.ops.is_empty()
            && self.bytes.is_empty()
            && self.glyphs.is_empty()
            && self.path.is_empty()
            && self.commands.is_empty()
        {
            return Some(chunk.journal);
        }
        if chunk.remaining != 0
            || !self.bytes.is_empty()
            || !self.glyphs.is_empty()
            || !self.path.is_empty()
            || !self.commands.is_empty()
        {
            match &mut chunk.journal.ops[0] {
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Image { pixels: data, .. },
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Image { pixels: data, .. },
                        ..
                    },
                )
                | Op::Load(_, data) => append(&mut self.bytes, data, chunk.remaining),
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Glyphs { glyphs, .. },
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Glyphs { glyphs, .. },
                        ..
                    },
                ) => append(&mut self.glyphs, glyphs, chunk.remaining),
                Op::Create(
                    _,
                    Visual {
                        paint: Paint::Vector(image),
                        ..
                    },
                )
                | Op::Set(
                    _,
                    Visual {
                        paint: Paint::Vector(image),
                        ..
                    },
                ) => append(
                    &mut self.commands,
                    &mut Arc::make_mut(image).commands,
                    chunk.remaining,
                ),
                Op::Create(_, visual) | Op::Set(_, visual) => append(
                    &mut self.path,
                    visual.paint.path_mut().unwrap(),
                    chunk.remaining,
                ),
                _ => unreachable!("expected continuation of a payload"),
            }
            if chunk.remaining != 0 {
                return None;
            }
        }
        if self.ops.is_empty() {
            self.ops.reserve_exact(chunk.total_ops);
        }
        self.ops.append(&mut chunk.journal.ops);
        if !chunk.last {
            return None;
        }
        chunk.journal.ops = core::mem::take(&mut self.ops);
        Some(chunk.journal)
    }
}

fn append<T: Copy>(buffer: &mut Vec<T>, data: &mut Arc<[T]>, remaining: usize) {
    if buffer.is_empty() {
        buffer.reserve_exact(data.len() + remaining);
    }
    buffer.extend_from_slice(data);
    if remaining == 0 {
        *data = core::mem::take(buffer).into();
    }
}

#[test]
fn mixed_payloads_round_trip_at_uneven_chunk_boundaries() {
    use syna_scene::Ids;
    let id = Ids::default().allocate();
    let visual = Visual {
        bounds: Default::default(),
        clip: Default::default(),
        translation: [0., 0.],
        color: 1,
        order: 0,
        parent: None,
        paint: Paint::Glyphs {
            font: 1,
            size: 12.,
            glyphs: (0..37)
                .map(|id| Glyph {
                    id,
                    x: id as f32,
                    y: 1.,
                })
                .collect(),
        },
    };
    let journal = Transaction {
        base: None,
        epoch: 5,
        ops: vec![
            Op::Load(1, (0..251).collect()),
            Op::Create(id, visual.clone()),
            Op::Set(
                id,
                Visual {
                    paint: Paint::Image {
                        width: 7,
                        height: 9,
                        pixels: (0..252).collect(),
                    },
                    ..visual.clone()
                },
            ),
            Op::Set(
                id,
                Visual {
                    paint: Paint::Vector(Arc::new(VectorImage {
                        width: 24.,
                        height: 24.,
                        commands: (0..99).map(VectorOp::Solid).collect(),
                    })),
                    ..visual.clone()
                },
            ),
            Op::Animate(id, 17),
            Op::Set(id, visual),
            Op::Animate(id, 23),
        ],
    };
    let minimum = Transfer::minimum(&journal);
    for limit in [minimum, minimum + 1, minimum + 55, 512, journal.bytes() - 1] {
        let mut transfer = Transfer::new(journal.clone());
        let mut assembly = Assembly::default();
        loop {
            let chunk = transfer.next(limit);
            assert!(chunk.journal.bytes() <= limit);
            let result = assembly.push(chunk);
            assert_eq!(result.is_some(), transfer.finished());
            if let Some(result) = result {
                assert_eq!((result.base, result.epoch), (None, 5));
                assert_eq!(result.ops, journal.ops);
                break;
            }
        }
    }
}

#[test]
fn oversized_vectors_paths_and_clips_restart_without_publishing_a_prefix() {
    use syna_scene::{Brush, Ids, Scene};
    let mut ids = Ids::default();
    let parent = ids.allocate();
    let child = ids.allocate();
    let mut elements = vec![PathEl::MoveTo((0., 0.).into())];
    elements.extend(
        (0..4000).map(|index| PathEl::LineTo(((index % 100) as f64, (index / 100) as f64).into())),
    );
    elements.push(PathEl::ClosePath);
    let commands = core::iter::once(VectorOp::Solid(255))
        .chain(elements.iter().copied().map(VectorOp::Path))
        .chain([VectorOp::Fill { even_odd: false }])
        .collect();
    let shape = Shape::Path(elements.into());
    let clip = Visual {
        parent: None,
        order: 0,
        bounds: Default::default(),
        clip: Default::default(),
        translation: [0., 0.],
        color: 0,
        paint: Paint::Clip(shape.clone().into()),
    };
    let layer = Visual {
        parent: Some(parent),
        paint: Paint::Layer(
            Layer::Fill {
                shape,
                brush: Brush::Solid(255),
            }
            .into(),
        ),
        ..clip.clone()
    };
    let image = Visual {
        paint: Paint::Vector(Arc::new(VectorImage {
            width: 100.,
            height: 40.,
            commands,
        })),
        order: 1,
        ..clip.clone()
    };
    let journal = Transaction {
        epoch: 3,
        base: None,
        ops: vec![
            Op::Create(ids.allocate(), image),
            Op::Create(parent, clip),
            Op::Create(child, layer),
        ],
    };
    let limit = 1024;
    assert!(journal.bytes() > 100 * limit);
    let mut scene = Scene::default();
    for interrupted in [true, false] {
        let mut transfer = Transfer::new(journal.clone());
        let mut assembly = Assembly::default();
        for index in 0.. {
            if interrupted && index == 5 {
                break;
            }
            let chunk = transfer.next(limit);
            assert!(chunk.journal.bytes() <= limit);
            if let Some(snapshot) = assembly.push(chunk) {
                assert!(transfer.finished());
                assert_eq!(snapshot.ops, journal.ops);
                let mut invalid = snapshot.clone();
                invalid.ops.push(Op::Destroy(parent));
                assert!(scene.apply(&invalid).is_err());
                assert_eq!(scene.epoch, 0);
                scene.apply(&snapshot).unwrap();
                break;
            }
            assert_eq!(scene.epoch, 0);
        }
    }
    assert_eq!(scene.epoch, 3);
}
