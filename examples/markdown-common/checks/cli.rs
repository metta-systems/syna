/// Open a Markdown file or run a reader check.
#[derive(argh::FromArgs)]
pub struct Options {
    /// reduce animation
    #[argh(switch)]
    pub reduced_motion: bool,
    /// open the live inspector
    #[argh(switch)]
    pub inspect: bool,
    /// record inspection history during replay or typing
    #[argh(switch)]
    pub record: bool,
    /// print the inspection trace
    #[argh(switch)]
    pub inspect_trace: bool,
    /// exercise GPU stalls
    #[argh(switch)]
    pub gpu_stall: bool,
    /// measure locale changes
    #[argh(switch)]
    pub locales: bool,
    /// measure text edits
    #[argh(switch)]
    pub typing: bool,
    /// replay on the GPU
    #[argh(switch)]
    pub gpu_replay: bool,
    /// replay on the CPU
    #[argh(switch)]
    pub replay: bool,
    /// run the native smoke test
    #[argh(switch)]
    pub smoke: bool,
    /// compare the fixed sample and save captures
    #[argh(option, arg_name = "directory")]
    pub compare: Option<std::path::PathBuf>,
    /// run a KDL script and save captures to the positional directory
    #[argh(option, arg_name = "script")]
    pub headless: Option<std::path::PathBuf>,
    /// input Markdown file, or output directory with --headless
    #[argh(positional)]
    pub path: Option<std::path::PathBuf>,
}

impl Options {
    pub fn validate(&self) -> Result<(), String> {
        let modes = [
            self.inspect_trace,
            self.gpu_stall,
            self.locales,
            self.typing,
            self.gpu_replay,
            self.replay,
            self.smoke,
            self.compare.is_some(),
            self.headless.is_some(),
        ];
        let count = modes.into_iter().filter(|enabled| *enabled).count();
        if count > 1 {
            return Err("choose one reader mode".into());
        }
        if self.headless.is_some() && self.path.is_none() {
            return Err("--headless requires SCRIPT OUTPUT".into());
        }
        if self.path.is_some() && self.headless.is_none() && count != 0 {
            return Err("a Markdown file cannot be combined with a check".into());
        }
        if self.record && !(self.replay || self.gpu_replay || self.typing) {
            return Err("--record requires --replay, --gpu-replay or --typing".into());
        }
        if self.inspect && !cfg!(feature = "live-inspector") {
            return Err("rebuild with --features live-inspector".into());
        }
        if (self.inspect_trace || self.record) && !cfg!(feature = "inspect") {
            return Err("rebuild with --features inspect".into());
        }
        if (self.compare.is_some() || self.headless.is_some()) && !cfg!(feature = "headless") {
            return Err("rebuild with --features headless".into());
        }
        if self.reduced_motion && !cfg!(feature = "desktop") {
            return Err("rebuild with --features desktop".into());
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use argh::FromArgs;
    #[test]
    fn reader_arguments_distinguish_replay_outputs_from_documents() {
        let parse = |args: &[&str]| Options::from_args(&["reader"], args);
        let options = parse(&["--headless", "read.kdl", "out"]).unwrap();
        assert_eq!(options.headless.unwrap(), std::path::Path::new("read.kdl"));
        assert_eq!(options.path.unwrap(), std::path::Path::new("out"));
        let file = parse(&["--reduced-motion", "--", "-draft.md"]).unwrap();
        assert_eq!(file.path.unwrap(), std::path::Path::new("-draft.md"));
        assert!(file.reduced_motion);
        assert!(
            parse(&["--headless", "read.kdl"])
                .unwrap()
                .validate()
                .is_err()
        );
        assert!(
            parse(&["--typing", "--replay"])
                .unwrap()
                .validate()
                .is_err()
        );
        assert!(parse(&["--unknown"]).is_err());
    }
}
