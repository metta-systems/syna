//! Map between the original UTF-8 bytes and one rendered paragraph.
use {
    core::ops::Range,
    syna_markdown::{Block, Document, Kind, Span},
};

fn map(offset: usize, from: &Range<usize>, to: &Range<usize>) -> usize {
    if offset <= from.start {
        return to.start;
    }
    if offset >= from.end {
        return to.end;
    }
    if from.len() == to.len() {
        to.start + offset - from.start
    } else {
        to.start
    }
}

pub fn display(block: &Block, source: usize) -> usize {
    if let Kind::Table { cells, .. } = &block.kind
        && let Some(cell) = cells
            .iter()
            .find(|cell| (cell.source.start..=cell.source.end).contains(&source))
    {
        let spans = block
            .spans
            .iter()
            .filter(|span| cell.display.contains(&span.display.start));
        for span in spans {
            if source <= span.source.end {
                return map(source, &span.source, &span.display);
            }
        }
        return cell.display.end;
    }
    for span in &block.spans {
        if source <= span.source.end {
            return map(source, &span.source, &span.display);
        }
    }
    block.text.len()
}

pub fn source(block: &Block, display: usize, upstream: bool) -> usize {
    if let Kind::Table { cells, .. } = &block.kind
        && let Some(cell) = cells.iter().find(|cell| cell.display.end == display)
    {
        return block
            .spans
            .iter()
            .find(|span| span.display.end == display)
            .map_or(cell.source.start, |span| span.source.end);
    }
    for span in &block.spans {
        if display < span.display.end || (upstream && display == span.display.end) {
            return map(display, &span.display, &span.source);
        }
    }
    block
        .spans
        .last()
        .map_or(block.source.start, |span| span.source.end)
}

// Replace complete display spans only. Generated bullets and syntax gaps may have
// zero width on one side of the mapping.
fn expose(block: &mut Block, raw: &str, bytes: Range<usize>, shown: Range<usize>) {
    let replacement = &raw[bytes.clone()];
    let shift = |position: usize| position - shown.len() + replacement.len();
    block.text.replace_range(shown.clone(), replacement);
    block.spans.retain_mut(|span| {
        if span.display.start >= shown.end {
            span.display = shift(span.display.start)..shift(span.display.end);
            true
        } else {
            span.display.end <= shown.start
        }
    });
    let index = block
        .spans
        .partition_point(|span| span.display.end <= shown.start);
    block.spans.insert(
        index,
        Span {
            display: shown.start..shown.start + replacement.len(),
            source: bytes,
        },
    );
    block.inline.retain_mut(|inline| {
        if inline.display.start >= shown.end {
            inline.display = shift(inline.display.start)..shift(inline.display.end);
        } else if inline.display.end > shown.start {
            if inline.display.start >= shown.start && inline.display.end <= shown.end {
                return false;
            }
            inline.display.end = shift(inline.display.end);
        }
        true
    });
}

pub fn active(document: &Document, byte: usize) -> usize {
    document
        .blocks
        .partition_point(|block| block.source.start <= byte)
        .saturating_sub(1)
}

/// Keep the rendered block only while editing exposes hidden source. A
/// synthetic blank row or a table can change the shape of the mounted tree.
pub(super) enum Overlay {
    Clean,
    Replaced(usize, Box<Block>),
    Structural,
}

fn replace(document: &mut Document, index: usize, block: Block) -> Overlay {
    let original = &mut document.blocks[index];
    if *original == block {
        return Overlay::Clean;
    }
    Overlay::Replaced(index, Box::new(core::mem::replace(original, block)))
}

pub(super) fn editable_block(document: &Document, byte: usize) -> Option<usize> {
    let index = active(document, byte);
    let block = document.blocks.get(index)?;
    (block.source.start <= byte
        && byte <= block.source.end
        && !(byte == block.source.end
            && (byte == 0 || document.source().as_bytes()[byte - 1] == b'\n')))
        .then_some(index)
}

/// Only the active construct changes projection. A blank line can own a caret
/// even though CommonMark emits no paragraph event for it.
pub(super) fn reveal(document: &mut Document, byte: usize) -> Overlay {
    let raw = document.source();
    let line_start = raw[..byte].rfind('\n').map_or(0, |offset| offset + 1);
    let line_end = raw[byte..]
        .find('\n')
        .map_or(raw.len(), |offset| byte + offset);
    let Some(index) = editable_block(document, byte) else {
        let mut block = Block {
            kind: Kind::Paragraph,
            source: line_start..line_end,
            text: String::new(),
            spans: vec![],
            inline: vec![],
        };
        expose(&mut block, raw, line_start..line_end, 0..0);
        let at = document
            .blocks
            .partition_point(|block| block.source.start < line_start);
        document.blocks.insert(at, block);
        return Overlay::Structural;
    };
    let mut block = document.blocks[index].clone();
    let end = block.source.start
        + raw[block.source.clone()]
            .trim_end_matches(['\r', '\n'])
            .len();
    let start = block.source.start;
    if let Kind::Table { cells, .. } = &block.kind {
        // Reveal only the active cell. On structural syntax (pipes or the
        // alignment line), show source so every delimiter remains editable.
        if let Some((index, cell)) = cells
            .iter()
            .enumerate()
            .find(|(_, cell)| (cell.source.start..=cell.source.end).contains(&byte))
        {
            let content = &raw[cell.source.clone()];
            let left = (cell.source.end - content.trim_start().len()).min(byte);
            let right = (cell.source.start + content.trim_end().len()).max(byte);
            let shown = cell.display.clone();
            let shift = |offset: usize| offset - shown.len() + (right - left);
            expose(&mut block, raw, left..right, shown.clone());
            if let Kind::Table { cells, .. } = &mut block.kind {
                cells[index].display.end = shift(shown.end);
                for cell in &mut cells[index + 1..] {
                    cell.display = shift(cell.display.start)..shift(cell.display.end);
                }
            }
        } else {
            block.kind = Kind::Code;
            let length = block.text.len();
            expose(&mut block, raw, start..end, 0..length);
        }
        document.blocks[index] = block;
        return Overlay::Structural;
    }
    let Some(first) = block.spans.first() else {
        let length = block.text.len();
        expose(&mut block, raw, start..end, 0..length);
        return replace(document, index, block);
    };
    // A soft break is a space in reading mode. Show the real line boundary
    // while editing this paragraph, retaining its original CRLF source range.
    for span in &block.spans {
        if &block.text[span.display.clone()] == " "
            && matches!(&raw[span.source.clone()], "\n" | "\r\n" | "\r")
        {
            block.text.replace_range(span.display.clone(), "\n");
        }
    }
    let prefix_end = block
        .inline
        .iter()
        .map(|inline| inline.source.start)
        .min()
        .unwrap_or(first.source.start)
        .min(first.source.start);
    let prefix_len = first.display.start;
    let active_inline = block
        .inline
        .iter()
        .filter(|inline| inline.source.start <= byte && byte <= inline.source.end)
        .min_by_key(|inline| inline.source.len())
        .cloned();
    if matches!(block.kind, Kind::Code) {
        let length = block.text.len();
        expose(&mut block, raw, start..end, 0..length);
    } else {
        if let Some(inline) = active_inline {
            expose(&mut block, raw, inline.source, inline.display);
        } else if let Some(span) = block
            .spans
            .iter()
            .find(|span| {
                span.source.contains(&byte)
                    && !matches!(&raw[span.source.clone()], "\n" | "\r\n" | "\r")
                    && raw[span.source.clone()] != block.text[span.display.clone()]
            })
            .cloned()
        {
            expose(&mut block, raw, span.source, span.display);
        }
        // CommonMark skips indentation after a soft break. Preserve those bytes
        // in edit mode so Enter in front of a space leaves it selectable.
        for pair in (1..block.spans.len()).rev() {
            let previous = &block.spans[pair - 1];
            let next = &block.spans[pair];
            let gap = previous.source.end..next.source.start;
            let position = previous.display.end;
            if !gap.is_empty()
                && &block.text[previous.display.clone()] == "\n"
                && raw[gap.clone()]
                    .chars()
                    .all(|character| matches!(character, ' ' | '\t'))
            {
                expose(&mut block, raw, gap, position..position);
            }
        }
        if prefix_end > start || prefix_len > 0 {
            expose(&mut block, raw, start..prefix_end, 0..prefix_len);
        }
    }
    replace(document, index, block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_active_inline_and_its_block_prefix_are_revealed() {
        let text = "# A **strong** and [link](https://local) with *other*";
        for (needle, expected) in [
            ("strong", "# A **strong** and link with other"),
            ("link", "# A strong and [link](https://local) with other"),
            ("other", "# A strong and link with *other*"),
        ] {
            let mut parsed = Document::parse(text);
            let caret = text.find(needle).unwrap() + 1;
            reveal(&mut parsed, caret);
            let block = &parsed.blocks[0];
            assert_eq!(block.text, expected);
            assert_eq!(source(block, display(block, caret), false), caret);
        }
    }

    #[test]
    fn nested_and_generated_spans_stay_on_character_boundaries() {
        for text in [
            "# **a *b* c** and `💡`",
            "- [x] [**λ** word](url) &amp; \\*",
            "\r\n\r\n",
            "✅\n\n> text",
            "~~abc~~\r\n\r\n```\ncode\n```",
            "|one|two|\n|---|---|\n|α|**b**|",
        ] {
            for caret in (0..=text.len()).filter(|&index| text.is_char_boundary(index)) {
                let mut parsed = Document::parse(text);
                reveal(&mut parsed, caret);
                for block in &parsed.blocks {
                    for span in &block.spans {
                        assert!(block.text.get(span.display.clone()).is_some());
                        assert!(text.get(span.source.clone()).is_some());
                    }
                    for inline in &block.inline {
                        assert!(block.text.get(inline.display.clone()).is_some());
                    }
                    for (byte, _) in block.text.char_indices() {
                        assert!(text.is_char_boundary(source(block, byte, false)));
                    }
                }
            }
        }
    }
}
