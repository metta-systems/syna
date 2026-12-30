use super::*;
#[test]
fn resizing_reflows_only_the_visible_range_and_anchors_the_leading_tile() {
    let mut viewport = Viewport::default();
    for count in [1000, 10000, 100000] {
        let sections = |lanes| {
            alloc::vec![
                Run {
                    count: 1,
                    lanes: 1,
                    extent: 120.,
                },
                Run {
                    count,
                    lanes,
                    extent: 50.,
                },
            ]
        };
        viewport.arrange(150., sections(3));
        viewport.scroll(327. - viewport.offset());
        assert_eq!(viewport.visible(1), 12..24);
        viewport.arrange(150., sections(2));
        assert_eq!(viewport.visible(1), 12..20);
        assert_eq!(viewport.position(1, 12), -7.);
    }
}

#[test]
fn pinned_header_overlaps_only_after_collapsing_and_fill_tracks_resize() {
    let mut viewport = Viewport::default();
    let sections = alloc::vec![
        (
            Section::Header {
                min: 40.,
                max: 100.,
            },
            Padding::default(),
        ),
        (
            Section::Items(Run {
                lanes: 1,
                count: 3,
                extent: 40.,
            }),
            Padding {
                before: 10.,
                after: 10.,
                start: 5.,
                end: 10.,
            },
        ),
        (Section::Fill { minimum: 100. }, Padding::default()),
    ];
    viewport.layout(200., sections.clone());
    viewport.scroll(30.);
    assert_eq!(viewport.geometry(0, 0, 320., 0.).extent, 70.);
    viewport.scroll(90.);
    assert_eq!(viewport.visible(0), 0..1);
    assert_eq!(viewport.geometry(0, 0, 320., 0.).extent, 40.);
    assert_eq!(viewport.visible_after(1, 40.), 1..3);
    let tile = viewport.geometry(1, 1, 320., 40.);
    assert_eq!(
        (
            tile.position,
            tile.constraints.offset,
            tile.constraints.cross
        ),
        (30., 10., 305.)
    );
    viewport.layout(500., sections);
    assert_eq!(viewport.run(2).extent, 260.);
    assert_eq!(viewport.offset(), 0.);
}

#[test]
fn variable_and_weighted_stops_are_continuous_and_bounded() {
    let variable = Carousel::variable(400., 10., alloc::vec![100., 230., 180.]);
    assert_eq!(variable.stop(1), 175.);
    assert_eq!(variable.tile(175., 1), (85., 230.));
    let carousel = Carousel::weighted(500., 10., 100000, 1., 4.);
    for index in [0, 1, 50000, 99999] {
        let offset = carousel.stop(index);
        assert_eq!(carousel.nearest(offset), index);
        assert!(carousel.visible(offset).len() <= 4);
        assert_eq!(carousel.tile(offset, index), (90., 320.));
        if index > 0 {
            let previous = carousel.tile(offset - 0.001, index);
            assert!((previous.0 - 90.).abs() < 0.01);
            let midway = (offset + carousel.stop(index - 1)) / 2.;
            let (left, width) = carousel.tile(midway, index - 1);
            assert_eq!(width, 200.);
            assert_eq!(carousel.tile(midway, index), (left + width + 10., width));
        }
    }
}

#[test]
fn large_grids_correct_once_per_revision_and_keep_the_leading_cell() {
    let mut viewport = Viewport::default();
    let sections = |lanes| {
        alloc::vec![
            (
                Section::Items(Run {
                    count: 1,
                    lanes: 1,
                    extent: 40.
                }),
                Padding::default()
            ),
            (
                Section::Variable(Run {
                    count: 100_000,
                    lanes,
                    extent: 50.
                }),
                Padding {
                    start: 10.,
                    end: 10.,
                    ..Padding::default()
                }
            ),
        ]
    };
    viewport.layout(150., sections(3));
    viewport.scroll(500_047.);
    assert_eq!(viewport.visible(1), 30_000..30_012);
    let mut calls = 0;
    assert!(
        viewport.measure_visible(324., 2., 1, |section, index, width| {
            assert_eq!((section, width), (1, 100.));
            calls += 1;
            Some([24., 58., 36.][index % 3])
        })
    );
    assert_eq!(calls, 9);
    assert!(!viewport.measure_visible(324., 2., 1, |_, _, _| panic!("remeasured")));
    assert_eq!(viewport.position(1, 30_003), 53.);
    viewport.set_row_extent(1, 1, 87., 1);
    assert_eq!(viewport.position(1, 30_000), -7.);
    viewport.layout(150., sections(2));
    viewport.measure_visible(140., 0., 2, |_, _, width| Some(width));
    assert_eq!(viewport.position(1, 30_000), -7.);
    assert_eq!(viewport.position(1, 30_002), 53.);
}

#[test]
fn last_incomplete_row_and_fill_follow_fractional_corrections() {
    let mut viewport = Viewport::default();
    viewport.layout(
        100.,
        alloc::vec![
            (
                Section::Variable(Run {
                    count: 3,
                    lanes: 2,
                    extent: 30.
                }),
                Padding::default()
            ),
            (Section::Fill { minimum: 10. }, Padding::default()),
        ],
    );
    viewport.measure_visible(200., 0., 1, |_, index, _| Some([14., 20., 0.5][index]));
    assert_eq!(viewport.position(1, 0), 20.5);
    assert_eq!(viewport.content_extent(), 100.);
    viewport.set_row_extent(0, 1, 90., 2);
    assert_eq!(viewport.content_extent(), 120.);
}

#[test]
fn pinned_header_preserves_first_exposed_row_during_correction() {
    let mut viewport = Viewport::default();
    viewport.layout(
        150.,
        alloc::vec![
            (Section::Header { min: 40., max: 80. }, Padding::default()),
            (
                Section::Variable(Run {
                    count: 100,
                    lanes: 1,
                    extent: 20.
                }),
                Padding::default()
            ),
        ],
    );
    viewport.scroll(85.);
    assert_eq!(viewport.position(1, 2), 35.);
    viewport.set_row_extent(1, 1, 55., 1);
    assert_eq!(viewport.position(1, 2), 35.);
    viewport.measure_visible(100., 0., 2, |_, index, _| {
        assert!(index >= 2);
        Some(25.)
    });
    assert_eq!(viewport.position(1, 2), 35.);
}

#[test]
fn uniform_estimates_match_arithmetic_path_at_edges_and_large_offsets() {
    let run = Run {
        count: 100_000,
        lanes: 3,
        extent: 27.5,
    };
    let mut fixed = Viewport::default();
    let mut variable = Viewport::default();
    fixed.arrange(165., alloc::vec![run]);
    variable.layout(
        165.,
        alloc::vec![(Section::Variable(run), Padding::default())],
    );
    assert!(fixed.rows[0].is_none());
    for offset in [0., 1., 27.5, 50_003., 1e8] {
        for viewport in [&mut fixed, &mut variable] {
            viewport.scroll(offset - viewport.offset());
        }
        assert_eq!(variable.visible(0), fixed.visible(0));
        for index in fixed.visible(0) {
            assert_eq!(
                variable.geometry(0, index, 600., 0.),
                fixed.geometry(0, index, 600., 0.)
            );
        }
    }
}

#[test]
#[ignore = "release geometry benchmark, excludes widget construction and rendering"]
fn profile_visible_rows() {
    extern crate std;
    use {core::hint::black_box, std::time::Instant};
    let run = Run {
        count: 100_000,
        lanes: 2,
        extent: 40.,
    };
    for section in [Section::Items(run), Section::Variable(run)] {
        let mut viewport = Viewport::default();
        viewport.layout(800., alloc::vec![(section, Padding::default())]);
        let start = Instant::now();
        for revision in 1..=10_000 {
            viewport.scroll(17.);
            if matches!(section, Section::Variable(_)) {
                viewport.measure_visible(640., 0., revision, |_, index, _| {
                    Some(36. + (index % 8) as f32)
                });
            }
            viewport.visit(640., 0., |_, index, geometry, _, _| {
                black_box((index, geometry));
            });
        }
        std::println!("{section:?} per step {:?}", start.elapsed() / 10_000);
    }
}
