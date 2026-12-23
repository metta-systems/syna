//! Portable symbolic fallbacks. Open draws an object into the viewing frame.
pub(super) fn fallback(name: &str) -> Option<&'static [u8]> {
    match name {
        "sidebar-show" => Some(include_bytes!("../../assets/icons/sidebar-show.svg")),
        "syna-open-object" => Some(include_bytes!("../../assets/icons/syna-open-object.svg")),
        "document-save-as" => Some(include_bytes!("../../assets/icons/document-save-as.svg")),
        "go-previous" => Some(include_bytes!("../../assets/icons/go-previous.svg")),
        "go-next" => Some(include_bytes!("../../assets/icons/go-next.svg")),
        "zoom-out" => Some(include_bytes!("../../assets/icons/zoom-out.svg")),
        "zoom-in" => Some(include_bytes!("../../assets/icons/zoom-in.svg")),
        "zoom-fit-width" => Some(include_bytes!("../../assets/icons/zoom-fit-width.svg")),
        "zoom-fit-best" => Some(include_bytes!("../../assets/icons/zoom-fit-best.svg")),
        "edit-undo" => Some(include_bytes!("../../assets/icons/edit-undo.svg")),
        "edit-redo" => Some(include_bytes!("../../assets/icons/edit-redo.svg")),
        "go-up" => Some(include_bytes!("../../assets/icons/go-up.svg")),
        "go-down" => Some(include_bytes!("../../assets/icons/go-down.svg")),
        "syna-highlight" => Some(include_bytes!("../../assets/icons/syna-highlight.svg")),
        "syna-box" => Some(include_bytes!("../../assets/icons/syna-box.svg")),
        "edit-find-replace" => Some(include_bytes!("../../assets/icons/edit-find-replace.svg")),
        "insert-comment" => Some(include_bytes!("../../assets/icons/insert-comment.svg")),
        "edit-delete" => Some(include_bytes!("../../assets/icons/edit-delete.svg")),
        _ => None,
    }
}
