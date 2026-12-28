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
