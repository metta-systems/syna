use syna_core::Label;

fn main() {
    let mut label = Label::new("Count: 0");
    println!("{}", label.text());

    for count in [1, 1] {
        if label.set_text(&format!("Count: {count}")) {
            println!("{}", label.text());
        }
    }
}
