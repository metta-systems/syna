//! Package the same data and typeface for the isolated HTML comparison.
#[path = "../../common/search_catalog.rs"]
mod catalog;

use {
    serde_json::{Value, json},
    std::fs,
};

fn main() -> std::io::Result<()> {
    let description: Value = serde_json::from_str(include_str!("../ui/search.json"))?;
    let fixture = json!({"surface":description["createSurface"],"apps":catalog::APPS});
    fs::create_dir_all("target/web")?;
    fs::write("target/web/search-fixture.json", fixture.to_string())?;
    fs::write("target/web/DejaVuSans.ttf", dejavu::sans::regular())
}
