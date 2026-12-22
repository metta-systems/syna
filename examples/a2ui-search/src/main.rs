#[path = "../../common/a2ui_search.rs"]
mod search;

fn main() -> Result<(), String> {
    search::run()
}

fn initial() -> String {
    include_str!("../ui/search.json").into()
}
