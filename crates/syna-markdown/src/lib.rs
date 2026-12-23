//! Markdown source and derived reading blocks. All offsets are UTF-8 bytes.
extern crate alloc;

use {
    alloc::{format, string::String, vec::Vec},
    core::ops::Range,
    pulldown_cmark::{Event, Options, Parser, Tag, TagEnd},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Heading(u8),
    Paragraph,
    Code,
    Mermaid,
    Quote,
    Item {
        depth: usize,
    },
    /// Row-major cells. The first row contains the column headers.
    Table {
        alignments: Vec<Alignment>,
        cells: Vec<Span>,
    },
    Footnote,
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub display: Range<usize>,
    pub source: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineKind {
    Strong,
    Emphasis,
    Strike,
    Code,
    Link(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    pub kind: InlineKind,
    pub source: Range<usize>,
    pub display: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub inline: Vec<Inline>,
    pub kind: Kind,
    pub source: Range<usize>,
    pub text: String,
    pub spans: Vec<Span>,
}

impl Block {
    fn new(kind: Kind, source: Range<usize>) -> Self {
        Self {
            kind,
            source,
            text: String::new(),
            spans: Vec::new(),
            inline: Vec::new(),
        }
    }

    fn push_inline(&mut self, inline: Inline) {
        // A single formatted range is common. Avoid allocating space for
        // four ranges in every such paragraph. Grow normally after that.
        if self.inline.is_empty() {
            self.inline.reserve_exact(1);
        }
        self.inline.push(inline);
    }

    fn push(&mut self, text: &str, source: Range<usize>) {
        let start = self.text.len();
        self.text.push_str(text);
        self.spans.push(Span {
            display: start..self.text.len(),
            source,
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    source: String,
    pub blocks: Vec<Block>,
}

impl Document {
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Keep the parser's complete tag ranges available for inline editing and link targets.
    pub fn events(&self) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES;
        Parser::new_ext(&self.source, options).into_offset_iter()
    }

    pub fn parse(source: impl Into<String>) -> Self {
        let mut document = Self {
            source: source.into(),
            blocks: Vec::new(),
        };
        let mut blocks = Vec::new();
        let mut current: Option<Block> = None;
        let mut lists: Vec<Option<u64>> = Vec::new();
        let mut quotes = 0;

        let mut open = Vec::new();
        let finish = |current: &mut Option<Block>, blocks: &mut Vec<Block>| {
            if let Some(mut block) = current.take() {
                if let Some(last) = block.spans.last() {
                    block.source.end = block.source.end.max(last.source.end);
                }
                blocks.push(block);
            }
        };
        for (event, range) in document.events() {
            match event {
                Event::Start(Tag::List(start)) => {
                    finish(&mut current, &mut blocks);
                    lists.push(start);
                }
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                }
                Event::Start(Tag::BlockQuote(_)) => quotes += 1,
                Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
                Event::Start(Tag::Item) => {
                    finish(&mut current, &mut blocks);
                    let mut block =
                        Block::new(Kind::Item { depth: lists.len() }, range.start..range.start);
                    match lists.last_mut() {
                        Some(Some(number)) => {
                            block.text = format!("{number}.  ");
                            *number += 1;
                        }
                        _ => block.text.push_str("•  "),
                    }
                    current = Some(block);
                }
                Event::Start(Tag::FootnoteDefinition(name)) => {
                    finish(&mut current, &mut blocks);
                    let mut block = Block::new(Kind::Footnote, range.start..range.start);
                    block.text = format!("[{name}]  ");
                    current = Some(block);
                }
                Event::Start(Tag::Paragraph) => {
                    if let Some(block) = current.as_mut() {
                        block.source.end = range.end;
                    } else {
                        current = Some(Block::new(
                            if quotes > 0 {
                                Kind::Quote
                            } else {
                                Kind::Paragraph
                            },
                            range,
                        ));
                    }
                }
                Event::Start(tag @ (Tag::Heading { .. } | Tag::CodeBlock(_) | Tag::HtmlBlock)) => {
                    finish(&mut current, &mut blocks);

                    let kind = match tag {
                        Tag::Heading { level, .. } => Kind::Heading(level as u8),

                        Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Fenced(info))
                            if info.split_whitespace().next().is_some_and(|language| {
                                language.eq_ignore_ascii_case("mermaid")
                            }) =>
                        {
                            Kind::Mermaid
                        }
                        _ => Kind::Code,
                    };
                    current = Some(Block::new(kind, range));
                }
                Event::Start(Tag::Table(alignments)) => {
                    finish(&mut current, &mut blocks);
                    let alignments = alignments
                        .into_iter()
                        .map(|alignment| match alignment {
                            pulldown_cmark::Alignment::Center => Alignment::Center,
                            pulldown_cmark::Alignment::Right => Alignment::Right,
                            _ => Alignment::Left,
                        })
                        .collect();
                    current = Some(Block::new(
                        Kind::Table {
                            alignments,
                            cells: Vec::new(),
                        },
                        range,
                    ));
                }
                Event::Start(Tag::TableCell) => {
                    let block = current.as_mut().unwrap();
                    let Kind::Table { alignments, cells } = &mut block.kind else {
                        unreachable!()
                    };
                    if !cells.is_empty() {
                        block
                            .text
                            .push(if cells.len().is_multiple_of(alignments.len()) {
                                '\n'
                            } else {
                                '\t'
                            });
                    }
                    cells.push(Span {
                        source: range,
                        display: block.text.len()..block.text.len(),
                    });
                }
                Event::End(TagEnd::TableCell) => {
                    let block = current.as_mut().unwrap();
                    if let Kind::Table { cells, .. } = &mut block.kind {
                        cells.last_mut().unwrap().display.end = block.text.len();
                    }
                }
                Event::End(
                    TagEnd::Paragraph
                    | TagEnd::Item
                    | TagEnd::Heading(_)
                    | TagEnd::FootnoteDefinition
                    | TagEnd::HtmlBlock
                    | TagEnd::CodeBlock
                    | TagEnd::Table,
                ) => finish(&mut current, &mut blocks),
                Event::Rule => {
                    finish(&mut current, &mut blocks);
                    blocks.push(Block::new(Kind::Rule, range));
                }
                Event::Start(
                    tag @ (Tag::Strong | Tag::Emphasis | Tag::Strikethrough | Tag::Link { .. }),
                ) => {
                    let block =
                        current.get_or_insert_with(|| Block::new(Kind::Paragraph, range.clone()));
                    let kind = match tag {
                        Tag::Strong => InlineKind::Strong,
                        Tag::Emphasis => InlineKind::Emphasis,
                        Tag::Link { dest_url, .. } => InlineKind::Link(dest_url.into_string()),
                        _ => InlineKind::Strike,
                    };
                    open.push(block.inline.len());
                    block.push_inline(Inline {
                        kind,
                        source: range,
                        display: block.text.len()..block.text.len(),
                    });
                }
                Event::End(
                    TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link,
                ) => {
                    if let (Some(block), Some(index)) = (current.as_mut(), open.pop()) {
                        block.inline[index].display.end = block.text.len();
                        block.source.end = block.source.end.max(range.end);
                    }
                }
                Event::Code(text) => {
                    let block =
                        current.get_or_insert_with(|| Block::new(Kind::Paragraph, range.clone()));
                    block.push_inline(Inline {
                        kind: InlineKind::Code,
                        source: range.clone(),
                        display: block.text.len()..block.text.len() + text.len(),
                    });
                    block.push(&text, range);
                }
                Event::Start(_) | Event::End(_) => {
                    // Tight list items have no paragraph event to include closing delimiters.
                    if let Some(block) = current.as_mut() {
                        block.source.end = block.source.end.max(range.end);
                    }
                }
                content => {
                    let block =
                        current.get_or_insert_with(|| Block::new(Kind::Paragraph, range.clone()));
                    match content {
                        Event::TaskListMarker(checked) => {
                            block.text.clear();
                            block.push(if checked { "☑  " } else { "☐  " }, range);
                        }
                        Event::FootnoteReference(name) => block.push(&format!("[{name}]"), range),
                        Event::SoftBreak => block.push(" ", range),
                        Event::HardBreak => block.push("\n", range),
                        Event::Text(text)
                        | Event::Html(text)
                        | Event::InlineHtml(text)
                        | Event::InlineMath(text)
                        | Event::DisplayMath(text) => block.push(&text, range),
                        _ => unreachable!(),
                    }
                }
            }
        }
        finish(&mut current, &mut blocks);
        document.blocks = blocks;
        document
    }

    /// Update a plain paragraph's leading prose without touching Markdown grammar.
    /// Require an alphabetic first character before and after the edit, no syntax before it
    /// and a following space or letter. Otherwise the caller must reparse.
    pub fn edit_prose(&mut self, index: usize, range: Range<usize>, replacement: &str) -> bool {
        let Some(block) = self.blocks.get(index) else {
            return false;
        };
        let Some(first) = block.spans.first() else {
            return false;
        };
        let plain = |text: &str| {
            text.chars()
                .all(|character| character.is_alphabetic() || character == ' ')
        };
        if block.kind != Kind::Paragraph
            || first.source.start != block.source.start
            || first.display.start != 0
            || range.start < first.source.start
            || range.start > range.end
            || range.end >= first.source.end
            || !self.source.is_char_boundary(range.start)
            || !self.source.is_char_boundary(range.end)
            || !self.source[first.source.start..].starts_with(char::is_alphabetic)
            || !self.source[range.end..]
                .starts_with(|character: char| character == ' ' || character.is_alphabetic())
            || !plain(&self.source[first.source.start..range.end])
            || !plain(replacement)
            // Leading whitespace could expose a list marker or indented code.
            || (range.start == first.source.start
                && !replacement.chars().chain(self.source[range.end..].chars())
                    .next().is_some_and(char::is_alphabetic))
            || self.source[first.source.clone()] != block.text[first.display.clone()]
        {
            return false;
        }
        let start = range.start - block.source.start;
        let shift = |position: usize| position - range.len() + replacement.len();
        let advance = |range: &mut Range<usize>| *range = shift(range.start)..shift(range.end);
        self.source.replace_range(range.clone(), replacement);
        let (block, rest) = self.blocks[index..].split_first_mut().unwrap();
        block
            .text
            .replace_range(start..start + range.len(), replacement);
        block.source.end = shift(block.source.end);
        let (first, spans) = block.spans.split_first_mut().unwrap();
        first.display.end = shift(first.display.end);
        first.source.end = shift(first.source.end);
        for span in spans {
            advance(&mut span.source);
            advance(&mut span.display);
        }
        for inline in &mut block.inline {
            advance(&mut inline.source);
            advance(&mut inline.display);
        }
        shift_blocks(rest, range.len(), replacement.len());
        true
    }

    /// Reparse one independent paragraph. False leaves the document intact
    /// when a block boundary or reference may depend on surrounding source.
    pub fn edit_paragraph(&mut self, index: usize, range: Range<usize>, replacement: &str) -> bool {
        let Some(block) = self.blocks.get(index) else {
            return false;
        };
        let start = block.source.start;
        let end = block.source.end;
        if block.kind != Kind::Paragraph
            || range.start < start
            || range.end > end
            || range.start > range.end
            || self.source.get(range.clone()).is_none()
            || (start != 0 && !self.source[..start].ends_with("\n\n"))
            || (end != self.source.len()
                && !(self.source[..end].ends_with('\n') && self.source[end..].starts_with('\n')))
        {
            return false;
        }
        let original = &self.source[start..end];
        if original.ends_with('\n') && range.end == end {
            return false;
        }
        let mut candidate = original.to_owned();
        candidate.replace_range(range.start - start..range.end - start, replacement);
        // Keep both boundaries intact. Alphabetic line starts exclude list
        // markers, setext headings, fences, definitions and blank lines.
        let independent = |text: &str| {
            !text.is_empty()
                && !text.contains('\r')
                && text
                    .lines()
                    .all(|line| line.starts_with(char::is_alphabetic))
        };
        if original.ends_with('\n') != candidate.ends_with('\n')
            || !independent(original)
            || !independent(&candidate)
            || (candidate.contains('[') && self.source.contains("]:"))
        {
            return false;
        }
        let mut parsed = Self::parse(candidate);
        if parsed.blocks.len() != 1
            || parsed.blocks[0].kind != Kind::Paragraph
            || parsed.blocks[0].source != (0..parsed.source.len())
        {
            return false;
        }
        shift_blocks(&mut parsed.blocks, 0, start);
        self.source.replace_range(range.clone(), replacement);
        self.blocks[index] = parsed.blocks.pop().unwrap();
        shift_blocks(
            &mut self.blocks[index + 1..],
            range.len(),
            replacement.len(),
        );
        true
    }

    pub fn headings(&self) -> impl Iterator<Item = (usize, &Block)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| matches!(block.kind, Kind::Heading(_)))
    }
}

fn shift_blocks(rest: &mut [Block], removed: usize, inserted: usize) {
    if removed == inserted {
        return;
    }
    let advance = |range: &mut Range<usize>| {
        range.start = range.start - removed + inserted;
        range.end = range.end - removed + inserted;
    };
    for block in rest {
        advance(&mut block.source);
        if let Kind::Table { cells, .. } = &mut block.kind {
            for cell in cells {
                advance(&mut cell.source);
            }
        }
        for span in &mut block.spans {
            advance(&mut span.source);
        }
        for inline in &mut block.inline {
            advance(&mut inline.source);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_edits_match_complete_parse_and_preserve_distant_cells() {
        for paragraph in ["Alpha **word**.", "Alpha [link](#section).", "Alpha தமிழில்"]
        {
            let mut document = Document::parse(format!(
                "# Title\n\n{paragraph}\n\n| title |\n| --- |\n| **cell** |\n"
            ));
            let at = document.blocks[1].source.start + 2;
            for insert in ["*", "\n", "_", "😊", "~~"] {
                assert!(
                    document.edit_paragraph(1, at..at, insert),
                    "{paragraph:?} {insert:?}"
                );
                assert_eq!(document, Document::parse(document.source()));
                assert!(document.edit_paragraph(1, at..at + insert.len(), ""));
                assert_eq!(document, Document::parse(document.source()));
            }
        }
        for (text, insert) in [
            ("Alpha", "\n\n"),
            ("Alpha", "\n# "),
            ("Alpha [ref]\n\n[ref]: /url", "*"),
            ("Alpha", "\n- item "),
        ] {
            let mut document = Document::parse(text);
            let before = document.clone();
            assert!(!document.edit_paragraph(0, 2..2, insert));
            assert_eq!(document, before);
        }
    }

    #[test]
    fn incremental_prose_matches_full_parse_and_rejects_delimiter_changes() {
        let mut document = Document::parse(
            "Hello world **bold** and [ref][id]\n\n# Next\n\n- item\n\n[id]: https://example.com",
        );
        for (range, text) in [
            (5..5, "β"),
            (5..7, ""),
            (2..4, "multiple words"),
            (2..16, ""),
        ] {
            assert!(document.edit_prose(0, range, text));
            assert_eq!(document, Document::parse(document.source()));
        }
        for text in ["*", "\n", "]", "<html>", "1. "] {
            assert!(!document.edit_prose(0, 1..1, text));
        }
    }

    #[test]
    fn paragraph_start_edits_preserve_syntax_and_later_offsets() {
        let prefix = "# Intro\n\n";
        let mut document = Document::parse(format!(
            "{prefix}A paragraph with **formatting**.\n\n[link](here)"
        ));
        let start = prefix.len();
        for (remove, insert) in [(0, "λ"), ("λ".len(), ""), (1, "Word")] {
            assert!(document.edit_prose(1, start..start + remove, insert));
            assert_eq!(document, Document::parse(document.source()));
        }
        for source in [
            "A # title",
            "A - item",
            "A    code",
            "A 1. item",
            "A > quote",
        ] {
            let mut document = Document::parse(source);
            for (range, text) in [(0..1, ""), (0..0, " "), (0..2, "# ")] {
                assert!(!document.edit_prose(0, range, text));
                assert_eq!(document.source(), source);
            }
        }
    }

    #[test]
    fn tables_keep_cell_ranges_and_alignment_across_prose_edits() {
        let mut document = Document::parse(
            "Hello world\n\n| A | B | C |\n|:--|:-:|--:|\n| **α** | x\\|y | |\n| short |",
        );
        let block = &document.blocks[1];
        let Kind::Table { alignments, cells } = &block.kind else {
            panic!()
        };
        assert_eq!(
            alignments,
            &[Alignment::Left, Alignment::Center, Alignment::Right]
        );
        assert_eq!(cells.len(), 9);
        assert_eq!(document.source()[cells[3].source.clone()].trim(), "**α**");
        assert_eq!(&block.text[cells[4].display.clone()], "x|y");
        assert!(cells[5].display.is_empty());
        assert!(document.edit_prose(0, 3..3, "more"));
        assert_eq!(document, Document::parse(document.source()));
    }

    #[test]
    fn tight_item_range_includes_link_destination_and_closing_emphasis() {
        let document = Document::parse("- [one](local) **two**\n  - three");
        assert_eq!(
            &document.source()[document.blocks[0].source.clone()],
            "- [one](local) **two**"
        );
    }

    #[test]
    fn source_is_lossless_across_extensions_and_incomplete_input() {
        let source = "# ✅\r\n\r\n# ✅\r\n\r\n- [x] ~~done~~ &amp; \\*\n  - nested\n\n| key | value |\n|---|---|\n| a | b |\n\n[x](https://example.org)[^1]\n\n[^1]: note\n\n```rs\nfn main()";
        let document = Document::parse(source);
        assert_eq!(document.source(), source);
        assert_eq!(document.headings().count(), 2);
        let blocks = &document.blocks;
        assert_eq!(blocks[2].text, "☑  done & *");
        assert_eq!(blocks[3].kind, Kind::Item { depth: 2 });
        assert!(matches!(blocks[4].kind, Kind::Table { .. }));
        assert_eq!(blocks[4].text, "key\tvalue\na\tb");
        assert_eq!(blocks[5].text, "x[1]");
        assert_eq!(blocks[6].kind, Kind::Footnote);
        assert_eq!(blocks[7].kind, Kind::Code);
        assert!(
            document
                .events()
                .any(|(event, _)| matches!(event, Event::Start(Tag::Link { .. })))
        );
        for block in blocks {
            assert!(source.get(block.source.clone()).is_some());
            for span in &block.spans {
                assert!(source.get(span.source.clone()).is_some());
                assert!(block.text.get(span.display.clone()).is_some());
            }
        }
        assert!(
            blocks[2]
                .spans
                .iter()
                .any(|span| &source[span.source.clone()] == "&amp;"
                    && &blocks[2].text[span.display.clone()] == "&")
        );
    }
}
