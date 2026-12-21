/// Run a development package with automatic rebuild and state restoration.
#[derive(argh::FromArgs)]
struct Options {
    /// package and binary name
    #[argh(positional)]
    package: String,
    /// arguments forwarded to the application
    #[argh(positional, greedy)]
    args: Vec<String>,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    syna_patch::launch::run(&options.package, &options.args)
}
