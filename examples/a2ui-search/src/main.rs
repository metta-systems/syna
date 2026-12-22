mod description;
#[path = "../../common/a2ui_search.rs"]
mod search;

fn main() -> Result<(), String> {
    search::run()
}
