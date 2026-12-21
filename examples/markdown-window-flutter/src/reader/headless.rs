use {super::*, syna::headless::Hosted};

impl Reader {
    pub fn headless() -> Hosted<Self> {
        Hosted::new(Self::with_gender(
            crate::SAMPLE.to_owned(),
            markdown_common::EDITOR_GENDER,
        ))
    }
}

#[cfg(test)]
include!("../../../markdown-common/checks/headless.rs");
