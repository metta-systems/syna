use {
    lopdf::{Stream, decode_text_string, dictionary},
    syna_pdf::{Document, PageSize, Raster},
};

fn fixture() -> Document {
    let mut pdf = lopdf::Document::with_version("1.7");
    let pages = pdf.new_object_id();
    let font =
        pdf.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let image = pdf.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 1,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        },
        vec![255, 0, 0, 0, 255, 0],
    ));
    let contents = pdf.add_object(Stream::new(
        dictionary! {},
        b"0 0 1 rg 0 0 20 20 re f q 100 0 0 20 30 10 cm /Picture Do Q q /Half gs 0 0 1 rg 40 15 80 10 re f Q BT /F1 14 Tf 40 60 Td (Syna) Tj ET".to_vec(),
    ));
    let first = pdf.add_object(dictionary! {
        "Type"=>"Page","Parent"=>pages,"Contents"=>contents,
        "MediaBox"=>vec![0.into(),0.into(),160.into(),100.into()],
        "Resources" => dictionary!{
            "Font" => dictionary!{"F1" => font},
            "XObject" => dictionary!{"Picture" => image},
            "ExtGState" => dictionary!{"Half" => dictionary!{"ca" => 0.5}},
        },
    });
    let annotations = pdf.add_object(Vec::<lopdf::Object>::new());
    let second = pdf.add_object(dictionary! {
        "Type"=>"Page","Parent"=>pages,"Rotate"=>90,"Annots"=>annotations,
        "MediaBox"=>vec![0.into(),0.into(),300.into(),200.into()],
        "CropBox"=>vec![10.into(),20.into(),250.into(),160.into()],
    });
    pdf.set_object(
        pages,
        dictionary! {"Type"=>"Pages","Count"=>2,"Kids"=>vec![first.into(),second.into()]},
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    Document::open(bytes).unwrap()
}

fn pixel(raster: &Raster, x: usize, y: usize) -> &[u8] {
    let start = (y * raster.width as usize + x) * 4;
    &raster.rgba[start..start + 4]
}

#[test]
fn renders_scaled_content_and_extracts_text() {
    let pdf = fixture();
    assert_eq!(pdf.page_count(), 2);
    assert!(pdf.outline().unwrap().is_empty());
    assert_eq!(
        pdf.size(1).unwrap(),
        PageSize {
            width: 140.,
            height: 240.
        }
    );
    assert_eq!(pdf.text(0).unwrap().trim(), "Syna");
    let raster = pdf.render(0, 2., 256000).unwrap();
    assert_eq!((raster.width, raster.height), (320, 200));
    assert_eq!(pixel(&raster, 10, 190), [0, 0, 255, 255]);
    assert_eq!(pixel(&raster, 10, 10), [255; 4]);
}

#[test]
fn rejects_bad_inputs_before_rendering() {
    assert!(Document::open(b"broken".to_vec()).is_err());
    let pdf = fixture();
    assert!(pdf.render(2, 1., 100000).is_err());
    assert!(pdf.render(0, 2., 255999).is_err());
    for scale in [0., -1., f32::NAN, f32::INFINITY, 1000.] {
        assert!(pdf.render(0, scale, usize::MAX).is_err());
    }
    assert!(pdf.annotate(1, [0., 0., 141., 8.], "outside").is_err());
}

#[test]
fn exported_comments_survive_repeated_edits_on_rotated_crop() {
    let original = fixture();
    let annotated =
        Document::open(original.annotate(1, [20., 30., 70., 80.], "வணக்கம்").unwrap()).unwrap();
    let bytes = annotated
        .annotate(1, [90., 90., 110., 110.], "second")
        .unwrap();
    let objects = lopdf::Document::load_mem(&bytes).unwrap();
    let comments = objects
        .get_page_annotations(objects.get_pages()[&2])
        .unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(
        decode_text_string(comments[0].get(b"Contents").unwrap()).unwrap(),
        "வணக்கம்"
    );
    let saved = Document::open(bytes).unwrap();
    assert_eq!(saved.comments(1).unwrap(), ["வணக்கம்", "second"]);
    let raster = saved.render(1, 1., 200000).unwrap();
    assert_eq!(pixel(&raster, 20, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&raster, 100, 90), [255, 0, 0, 255]);
    assert_eq!(pixel(&raster, 40, 50), [255; 4]);
    assert_eq!(
        pixel(&original.render(1, 1., 200000).unwrap(), 20, 50),
        [255; 4]
    );
    let rotated = Document::open(saved.rotate_clockwise(1).unwrap()).unwrap();
    assert_eq!(
        rotated.size(1).unwrap(),
        PageSize {
            width: 240.,
            height: 140.
        }
    );
    assert_eq!(
        pixel(&rotated.render(1, 1., 200000).unwrap(), 189, 20),
        [255, 0, 0, 255]
    );
    assert_eq!(rotated.text(0).unwrap().trim(), "Syna");
}

#[test]
fn replacing_one_run_preserves_shared_content_and_rejects_lossy_text() {
    let source = fixture();
    let mut objects = lopdf::Document::load_mem(&source.rotate_clockwise(1).unwrap()).unwrap();
    let pages = objects.get_pages();
    let first = objects.get_dictionary(pages[&1]).unwrap().clone();
    let second = objects.get_dictionary_mut(pages[&2]).unwrap();
    for field in ["Contents", "Resources"] {
        second.set(field, first.get(field.as_bytes()).unwrap().clone());
    }
    let mut bytes = Vec::new();
    objects.save_to(&mut bytes).unwrap();
    let original = Document::open(bytes).unwrap();
    let edited = Document::open(original.replace_run(0, "Syna", "Book").unwrap()).unwrap();
    assert_eq!(edited.text(0).unwrap().trim(), "Book");
    assert_eq!(edited.text(1).unwrap().trim(), "Syna");
    assert_eq!(original.text(0).unwrap().trim(), "Syna");
    let before = original.render(0, 1., 64000).unwrap();
    let after = edited.render(0, 1., 64000).unwrap();
    assert_ne!(before.rgba, after.rgba);
    assert_eq!(pixel(&after, 5, 95), [0, 0, 255, 255]);
    assert!(original.replace_run(0, "Syn", "New").is_err());
    assert!(original.replace_run(0, "Syna", "தமிழ்").is_err());
}

#[test]
fn scaled_region_matches_the_same_pixels_on_a_rotated_annotated_page() {
    let document =
        Document::open(fixture().annotate(1, [20., 30., 70., 80.], "tile").unwrap()).unwrap();
    let whole = document.render(1, 2., 600000).unwrap();
    let tile = document
        .render_region(1, 2., [32, 48], [64, 64], 16384)
        .unwrap();
    for (row, pixels) in tile.rgba.as_chunks::<256>().0.iter().enumerate() {
        let start = ((48 + row) * whole.width as usize + 32) * 4;
        assert_eq!(pixels, &whole.rgba[start..start + pixels.len()]);
    }
    assert!(
        document
            .render_region(1, 2., [32, 48], [64, 64], 16383)
            .is_err()
    );
    assert!(
        document
            .render_region(1, 2., [u32::MAX, 0], [64, 64], 16384)
            .is_err()
    );
    assert!(
        document
            .render_region(1, 2., [279, 479], [2, 1], 8)
            .is_err()
    );
    assert!(document.render_region(1, 2., [279, 479], [1, 1], 4).is_ok());
}

#[test]
fn adjacent_regions_reconstruct_text_and_graphics() {
    let document = fixture();
    let whole = document.render(0, 1.5, 160000).unwrap();
    assert_eq!(pixel(&whole, 75, 108), [255, 0, 0, 255]);
    let blended = pixel(&whole, 75, 120);
    assert!(blended[0].abs_diff(128) <= 1 && blended[2].abs_diff(128) <= 1);
    let mut stitched = vec![0; whole.rgba.len()];
    for x in (0..240).step_by(32) {
        let width = (240 - x).min(32);
        let region = document
            .render_region(0, 1.5, [x, 0], [width as u16, 150], 19200)
            .unwrap();
        for (row, bytes) in region.rgba.chunks_exact(width as usize * 4).enumerate() {
            let start = (row * 240 + x as usize) * 4;
            stitched[start..start + bytes.len()].copy_from_slice(bytes);
        }
    }
    assert!(stitched == whole.rgba);
}

#[test]
fn glyphs_match_displayed_coordinates() {
    let index = fixture().page_index(0).unwrap();
    assert_eq!(index.text, "Syna", "{index:?}");
    assert_eq!(index.glyphs.len(), 4);
    let [left, top, right, bottom] = index.glyphs[0].bounds;
    assert!(
        (left - 40.).abs() < 0.01
            && top < 40.
            && bottom > 40.
            && (5.0..14.).contains(&(right - left)),
        "{index:?}"
    );
}

#[test]
fn rotated_glyph_highlight_survives_export_in_display_coordinates() {
    use syna_pdf::{Annotation, Mark};
    let rotated = Document::open(fixture().rotate_clockwise(0).unwrap()).unwrap();
    let index = rotated.page_index(0).unwrap();
    assert_eq!(index.text, "Syna");
    let bounds = index.glyphs[0].bounds;
    assert!((bounds[1] - 40.).abs() < 0.01 && bounds[0] < 60. && bounds[2] > 60.);
    let mark = Annotation {
        page: 0,
        bounds,
        kind: Mark::Highlight,
        comment: "✓".into(),
    };
    let copy = Document::open(rotated.export(&[mark]).unwrap()).unwrap();
    assert_eq!(copy.comments(0).unwrap(), ["✓"]);
    let before = rotated.render(0, 2., 300000).unwrap();
    let after = copy.render(0, 2., 300000).unwrap();
    let mut changed = 0;
    for y in 0..usize::from(before.height) {
        for x in 0..usize::from(before.width) {
            if pixel(&before, x, y) != pixel(&after, x, y) {
                changed += 1;
                let [left, top, right, bottom] = bounds.map(|value| value * 2.);
                assert!((left - 1. ..=right + 1.).contains(&(x as f32)));
                assert!((top - 1. ..=bottom + 1.).contains(&(y as f32)));
            }
        }
    }
    assert!(changed > 50);
}
