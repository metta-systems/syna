use lopdf::{Document, Stream, dictionary};
pub fn fixture(pages: &[(i32, i32)], color: &str) -> Vec<u8> {
    let mut pdf = Document::with_version("1.7");
    let root = pdf.new_object_id();
    let contents = pdf.add_object(Stream::new(
        dictionary! {},
        format!("{color} rg 0 0 10000 10000 re f").into_bytes(),
    ));
    let mut children = Vec::<lopdf::Object>::new();
    for &(width, height) in pages {
        let page = pdf.add_object(dictionary! {
            "Type"=>"Page","Parent"=>root,"Contents"=>contents,
            "MediaBox"=>vec![0.into(),0.into(),width.into(),height.into()],
        });
        children.push(page.into());
    }
    pdf.set_object(
        root,
        dictionary! {"Type"=>"Pages","Count"=>children.len() as i64,"Kids"=>children},
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>root});
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    bytes
}
