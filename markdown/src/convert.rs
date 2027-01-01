//! From Markdown's events to blocks and inlines

use std::ops::Range;

use asciidocr::graph::build::{Block, Inline};
use log::warn;
use pulldown_cmark::{
    Event, HeadingLevel, LinkType, OffsetIter, Options as Syntax, Parser, Tag, TagEnd,
};

use crate::{Converted, Options};

/// The deepest level a section can have
const MAX_LEVEL: usize = 5;

/// How many spans can be inside each other. Any deeper ones are only their text: the backends
/// call themselves for each, and nobody writes this many
const MAX_DEPTH: usize = 50;

/// Reads a document's events and makes what they stand for
pub(crate) struct Converter<'a> {
    events: OffsetIter<'a>,
    /// Where each line starts
    lines: Vec<usize>,
    options: &'a Options,
    converted: Converted,
}

/// A span or link that hasn't ended
enum Open {
    Emphasis,
    Strong,
    Strikethrough,
    Superscript,
    Subscript,
    Link {
        address: String,
        line: usize,
    },
    /// An address by itself (`<https://x.com>`)
    Address {
        address: String,
        line: usize,
    },
    /// Something that is left out, with what is in it
    LeftOut,
}

impl<'a> Converter<'a> {
    pub(crate) fn new(markdown: &'a str, options: &'a Options) -> Self {
        let syntax = Syntax::ENABLE_TABLES
            | Syntax::ENABLE_FOOTNOTES
            | Syntax::ENABLE_STRIKETHROUGH
            | Syntax::ENABLE_TASKLISTS;
        let after_newlines = markdown.match_indices('\n').map(|(newline, _)| newline + 1);
        Converter {
            events: Parser::new_ext(markdown, syntax).into_offset_iter(),
            lines: std::iter::once(0).chain(after_newlines).collect(),
            options,
            converted: Converted::default(),
        }
    }

    pub(crate) fn convert(mut self) -> Converted {
        while let Some((event, place)) = self.events.next() {
            let line = self.line(&place);
            match event {
                Event::Start(Tag::Paragraph) => {
                    let inlines = self.inlines();
                    // (all of it can have been left out)
                    if !inlines.is_empty() {
                        self.push(Block::paragraph(inlines), line);
                    }
                }
                Event::Start(Tag::Heading { level, .. }) => self.heading(level, line),
                Event::Start(Tag::HtmlBlock) => self.html_block(line),
                Event::Start(tag) => {
                    warn!(
                        "Line {line}: {} can't be converted yet; leaving it out",
                        name_of(&tag)
                    );
                    self.skip(tag.to_end());
                }
                Event::Rule => {
                    warn!("Line {line}: A rule can't be converted yet; leaving it out");
                }
                // (the rest only comes in something that started)
                _ => {}
            }
        }
        self.converted
    }

    fn push(&mut self, block: Block, line: usize) {
        self.converted.blocks.push(block.at_line(line));
    }

    /// The line that something starts on, counting from 1
    fn line(&self, place: &Range<usize>) -> usize {
        self.lines.partition_point(|start| *start <= place.start)
    }

    fn heading(&mut self, level: HeadingLevel, line: usize) {
        let title = self.inlines();
        let written = level as usize;
        let mut level = written;
        if self.options.first_heading_is_title {
            if level == 1 {
                if self.converted.title.is_none() && self.converted.blocks.is_empty() {
                    self.converted.title = Some(title);
                    return;
                }
                warn!("Line {line}: A # heading that isn't the title is taken for a ##");
            }
            level = level.saturating_sub(1).max(1);
        }
        if level > MAX_LEVEL {
            warn!("Line {line}: A heading with level {written} is taken for one with {MAX_LEVEL}");
            level = MAX_LEVEL;
        }
        self.push(Block::section(level, title, []), line);
    }

    /// HTML between blocks: dropped, and reported unless it is only comments
    fn html_block(&mut self, line: usize) {
        let mut html = String::new();
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Html(text) | Event::Text(text) => html.push_str(&text),
                Event::End(TagEnd::HtmlBlock) => break,
                _ => {}
            }
        }
        if !without_comments(&html).trim().is_empty() {
            warn!("Line {line}: HTML can't be converted; leaving it out");
        }
    }

    /// Passes over what is in something that started, and its end
    fn skip(&mut self, end: TagEnd) {
        let mut depth = 0;
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Start(tag) if tag.to_end() == end => depth += 1,
                Event::End(tag) if tag == end => {
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
    }

    /// The text of the block that just started, up to its end
    fn inlines(&mut self) -> Vec<Inline> {
        // what is open, each with what came before it
        let mut open: Vec<(Open, Vec<Inline>)> = vec![];
        let mut inlines = vec![];
        while let Some((event, place)) = self.events.next() {
            let line = self.line(&place);
            match event {
                Event::Start(tag) => {
                    open.push((start(tag, line), std::mem::take(&mut inlines)));
                }
                Event::End(_) => {
                    let Some((ended, before)) = open.pop() else {
                        // the block's own
                        break;
                    };
                    let inside = std::mem::replace(&mut inlines, before);
                    if open.len() < MAX_DEPTH {
                        inlines.extend(ended.around(inside));
                    } else {
                        inlines.extend(inside);
                    }
                }
                Event::Text(text) => inlines.push(Inline::text(&text)),
                Event::Code(code) => inlines.push(Inline::code([Inline::text(&code)])),
                Event::SoftBreak => inlines.push(Inline::text("\n")),
                Event::HardBreak => inlines.extend([Inline::line_break(), Inline::text("\n")]),
                Event::InlineHtml(html) => {
                    // (one warning is enough for an element)
                    if !html.starts_with("</") && !without_comments(&html).is_empty() {
                        warn!("Line {line}: HTML can't be converted; leaving out {html}");
                    }
                }
                Event::FootnoteReference(label) => {
                    warn!("Line {line}: A footnote can't be converted yet; leaving out [^{label}]");
                }
                // (not in the syntax that is on, or not in a paragraph or heading)
                _ => {}
            }
        }
        inlines
    }
}

/// What starts in text
fn start(tag: Tag, line: usize) -> Open {
    match tag {
        Tag::Emphasis => Open::Emphasis,
        Tag::Strong => Open::Strong,
        Tag::Strikethrough => Open::Strikethrough,
        Tag::Superscript => Open::Superscript,
        Tag::Subscript => Open::Subscript,
        Tag::Link {
            link_type: LinkType::Autolink,
            dest_url,
            ..
        } => Open::Address {
            address: dest_url.into_string(),
            line,
        },
        Tag::Link {
            link_type,
            dest_url,
            ..
        } => Open::Link {
            address: match link_type {
                LinkType::Email => format!("mailto:{dest_url}"),
                _ => dest_url.into_string(),
            },
            line,
        },
        tag => {
            warn!(
                "Line {line}: {} can't be converted yet; leaving it out",
                name_of(&tag)
            );
            Open::LeftOut
        }
    }
}

impl Open {
    /// This, now that it has ended, around what is in it
    fn around(self, inlines: Vec<Inline>) -> Option<Inline> {
        Some(match self {
            Open::Emphasis => Inline::emphasis(inlines),
            Open::Strong => Inline::strong(inlines),
            Open::Strikethrough => Inline::styled("line-through", inlines),
            Open::Superscript => Inline::superscript(inlines),
            Open::Subscript => Inline::subscript(inlines),
            Open::Link { address, line } => match address.strip_prefix('#') {
                Some(id) => Inline::cross_reference(id, inlines),
                None => Inline::link(&address, inlines),
            }
            .at_line(line),
            Open::Address { address, line } => Inline::link(&address, []).at_line(line),
            Open::LeftOut => return None,
        })
    }
}

/// What to call something in a warning
fn name_of(tag: &Tag) -> &'static str {
    match tag {
        Tag::BlockQuote(_) => "A block quote",
        Tag::CodeBlock(_) => "A code block",
        Tag::List(_) => "A list",
        Tag::FootnoteDefinition(_) => "A footnote",
        Tag::Table(_) => "A table",
        Tag::Image { .. } => "An image",
        _ => "Something",
    }
}

/// What is left of some HTML without its comments. One that doesn't end goes on to the end
fn without_comments(html: &str) -> String {
    let mut left = String::new();
    let mut rest = html;
    while let Some((before, comment)) = rest.split_once("<!--") {
        left.push_str(before);
        rest = comment.split_once("-->").map_or("", |(_, after)| after);
    }
    left + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::comment("<!-- a -->\n", "\n")]
    #[case::around("<b><!-- a --></b><!-- b\n-->", "<b></b>")]
    #[case::unclosed("a<!-- b", "a")]
    #[case::none("<br>", "<br>")]
    fn test_without_comments(#[case] html: &str, #[case] expected: &str) {
        assert_eq!(without_comments(html), expected);
    }
}
