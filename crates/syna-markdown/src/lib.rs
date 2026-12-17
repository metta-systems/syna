//! Markdown source and derived reading blocks. All offsets are UTF-8 bytes.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};
use core::ops::Range;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Heading(u8),
    Paragraph,
    Code,
    Quote,
    Item { depth: usize },
    TableHeader,
    TableRow,
    Footnote,
    Rule,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub display: Range<usize>,
    pub source: Range<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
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
        }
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
        let mut cells = 0;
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
                Event::Start(
                    tag @ (Tag::Heading { .. }
                    | Tag::CodeBlock(_)
                    | Tag::TableHead
                    | Tag::TableRow
                    | Tag::HtmlBlock),
                ) => {
                    finish(&mut current, &mut blocks);
                    cells = 0;
                    let kind = match tag {
                        Tag::Heading { level, .. } => Kind::Heading(level as u8),
                        Tag::TableHead => Kind::TableHeader,
                        Tag::TableRow => Kind::TableRow,
                        _ => Kind::Code,
                    };
                    current = Some(Block::new(kind, range));
                }
                Event::Start(Tag::TableCell) => {
                    if cells > 0
                        && let Some(block) = current.as_mut()
                    {
                        block.text.push_str("    │    ");
                    }
                    cells += 1;
                }
                Event::End(
                    TagEnd::Paragraph
                    | TagEnd::Item
                    | TagEnd::Heading(_)
                    | TagEnd::FootnoteDefinition
                    | TagEnd::HtmlBlock
                    | TagEnd::CodeBlock
                    | TagEnd::TableHead
                    | TagEnd::TableRow,
                ) => finish(&mut current, &mut blocks),
                Event::Rule => {
                    finish(&mut current, &mut blocks);
                    blocks.push(Block::new(Kind::Rule, range));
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
                        | Event::Code(text)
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
    pub fn headings(&self) -> impl Iterator<Item = (usize, &Block)> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| matches!(block.kind, Kind::Heading(_)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(blocks[4].kind, Kind::TableHeader);
        assert_eq!(blocks[5].text, "a    │    b");
        assert_eq!(blocks[6].text, "x[1]");
        assert_eq!(blocks[7].kind, Kind::Footnote);
        assert_eq!(blocks[8].kind, Kind::Code);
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
