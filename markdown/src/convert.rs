//! From Markdown's events to blocks and inlines

use std::collections::HashMap;
use std::iter::Peekable;
use std::path::Path;
use std::vec::IntoIter;

use asciidocr::graph::build::{Block, HorizontalAlignment, Inline, ListItem, TableRow};
use log::warn;
use pulldown_cmark::{
    Alignment, CodeBlockKind, CowStr, Event, HeadingLevel, LinkType, Options as Syntax, Parser,
    Tag, TagEnd,
};

use crate::{CodeBlock, Converted, Options};

/// The deepest level a section can have
const MAX_LEVEL: usize = 5;

/// How many lists and quotes can be inside each other. A deeper one is made a paragraph. The HTML
/// backends' templates can only go so deep, and what is in them counts too
const MAX_NESTED: usize = 8;

/// How many spans can be inside each other, for the same reason. Any deeper ones are only their
/// text. (A footnote's are counted apart, so there can be twice as many)
const MAX_SPANS: usize = 6;

/// What a caller makes of a code block, if it isn't left to us
pub(crate) type Hook<'h> = dyn FnMut(&CodeBlock) -> Option<Vec<Block>> + 'h;

/// Some Markdown's events, each with its line, if its first is this one
pub(crate) fn read<'a>(
    markdown: &'a str,
    first_line: usize,
    options: &Options,
) -> Vec<(Event<'a>, usize)> {
    let mut syntax = Syntax::ENABLE_TABLES
        | Syntax::ENABLE_FOOTNOTES
        | Syntax::ENABLE_STRIKETHROUGH
        | Syntax::ENABLE_TASKLISTS;
    syntax.set(Syntax::ENABLE_SMART_PUNCTUATION, options.smart_punctuation);
    let newlines: Vec<usize> = markdown.match_indices('\n').map(|(at, _)| at).collect();
    Parser::new_ext(markdown, syntax)
        .into_offset_iter()
        .map(|(event, place)| {
            let before = newlines.partition_point(|newline| *newline < place.start);
            (event, first_line + before)
        })
        .collect()
}

/// Goes before what would start a block, so that it is text. (Unicode has this one for programs' own
/// use, so it isn't in any text. A backslash would do for most, but not for `---`, which can be a
/// dash)
const GUARD: char = '\u{fdd0}';

/// As [`read`], but for text, in which nothing starts a block except blank lines and footnotes
pub(crate) fn read_text(
    markdown: &str,
    first_line: usize,
    options: &Options,
) -> Vec<(Event<'static>, usize)> {
    let mut guarded = String::with_capacity(markdown.len());
    let mut is_first = true;
    for line in markdown.split_inclusive('\n') {
        let text = line.trim_start_matches([' ', '\t']);
        // (what is further in can be a footnote's, but the first line would be code)
        if !is_first {
            guarded.push_str(&line[..line.len() - text.len()]);
        }
        if !text.trim().is_empty() {
            is_first = false;
        }
        if starts_block(text.trim_end()) {
            guarded.push(GUARD);
        }
        guarded.push_str(text);
    }
    let unguarded = |text: CowStr| CowStr::from(text.replace(GUARD, ""));
    read(&guarded, first_line, options)
        .into_iter()
        .map(|(event, line)| {
            let event = match event {
                Event::Text(text) => Event::Text(unguarded(text)),
                Event::Code(code) => Event::Code(unguarded(code)),
                event => event.into_static(),
            };
            (event, line)
        })
        .collect()
}

/// Whether a line would start a block, or make one of the line before it. It can say so of one that
/// wouldn't, as long as that is the same with a [`GUARD`]
fn starts_block(line: &str) -> bool {
    let is_marker = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
    let without_digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let without_hashes = line.trim_start_matches('#');
    // `***`, `---` and `___`; what is under a heading (`===`) or a table's header (`|--|:-:|`)
    let is_line_of = |marks: &[char]| !line.is_empty() && line.chars().all(|c| marks.contains(&c));
    line.starts_with('>')
        || line.starts_with("```")
        || line.starts_with("~~~")
        // (a comment can go on past a blank line, but only as a block)
        || (line.starts_with('<') && (!line.starts_with("<!--") || line.contains("-->")))
        || line.strip_prefix(['-', '+', '*']).is_some_and(is_marker)
        || (without_digits.len() < line.len()
            && without_digits.strip_prefix(['.', ')']).is_some_and(is_marker))
        || (without_hashes.len() < line.len() && is_marker(without_hashes))
        || is_line_of(&['*', ' ', '\t'])
        || is_line_of(&['_', ' ', '\t'])
        || is_line_of(&['=', ' ', '\t'])
        || is_line_of(&['-', '|', ':', ' ', '\t'])
}

/// Reads a document's events and makes what they stand for
pub(crate) struct Converter<'a, 'h> {
    events: Peekable<IntoIter<(Event<'a>, usize)>>,
    options: &'h Options,
    hook: &'h mut Hook<'h>,
    converted: Converted,
    /// The footnotes, by their label in lowercase (its case doesn't count)
    notes: HashMap<String, Note>,
    /// How many lists and quotes are open
    depth: usize,
    /// The footnotes are being read, ahead of everything else
    reading_notes: bool,
    /// A footnote is being read, which can't have one of its own
    in_note: bool,
}

/// A footnote's definition
struct Note {
    inlines: Vec<Inline>,
    label: String,
    line: usize,
    is_used: bool,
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
    /// A block in a footnote, which only keeps its text
    Block,
    /// Something that is left out, with what is in it
    LeftOut,
}

impl<'a, 'h> Converter<'a, 'h> {
    pub(crate) fn new(
        events: Vec<(Event<'a>, usize)>,
        options: &'h Options,
        hook: &'h mut Hook<'h>,
    ) -> Self {
        Converter {
            events: events.into_iter().peekable(),
            options,
            hook,
            converted: Converted::default(),
            notes: HashMap::new(),
            depth: 0,
            reading_notes: false,
            in_note: false,
        }
    }

    /// Converts the events as a document
    pub(crate) fn convert(mut self) -> Converted {
        self.read_notes();
        while let Some((event, line)) = self.events.next() {
            let blocks = self.blocks(event, line);
            self.converted.blocks.extend(blocks);
        }
        self.report_unused_notes();
        self.converted
    }

    /// Converts the events as text
    pub(crate) fn convert_inlines(mut self) -> Vec<Inline> {
        self.read_notes();
        let inlines = self.inlines();
        self.report_unused_notes();
        inlines
    }

    /// Reads only the footnotes, which can come after what refers to them
    fn read_notes(&mut self) {
        let events = self.events.clone();
        self.reading_notes = true;
        while let Some((event, line)) = self.events.next() {
            if let Event::Start(Tag::FootnoteDefinition(label)) = event {
                self.note(&label, line);
            }
        }
        self.reading_notes = false;
        self.events = events;
    }

    fn report_unused_notes(&self) {
        let mut unused: Vec<&Note> = self.notes.values().filter(|note| !note.is_used).collect();
        unused.sort_by_key(|note| note.line);
        for Note { line, label, .. } in unused {
            warn!("Line {line}: Nothing refers to the footnote [^{label}]; leaving it out");
        }
    }

    /// Reads the footnote that just started
    fn note(&mut self, label: &str, line: usize) {
        let in_note = std::mem::replace(&mut self.in_note, true);
        let (inlines, is_one_paragraph) = self.text(vec![], Until::End);
        self.in_note = in_note;
        let key = label.to_lowercase();
        if self.notes.contains_key(&key) {
            warn!(
                "Line {line}: There is another footnote [^{label}] before this one; leaving it out"
            );
            return;
        }
        if !is_one_paragraph {
            warn!(
                "Line {line}: The footnote [^{label}] is made one paragraph, as it can only be text"
            );
        }
        let note = Note {
            inlines,
            label: label.to_string(),
            line,
            is_used: false,
        };
        self.notes.insert(key, note);
    }

    /// The footnote that something refers to, in the place of its mark. Another reference to it
    /// repeats it
    fn note_for(&mut self, label: &str, line: usize) -> Option<Inline> {
        if self.in_note {
            warn!("Line {line}: A footnote can't be in another; leaving out [^{label}]");
            return None;
        }
        // (without a definition, it is text, and doesn't get here)
        let note = self.notes.get_mut(&label.to_lowercase())?;
        note.is_used = true;
        Some(Inline::footnote(note.inlines.clone()).at_line(line))
    }

    /// What the event starts, if that isn't left out: one block, unless the caller makes more of a
    /// code block
    fn blocks(&mut self, event: Event, line: usize) -> Vec<Block> {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => self.code_block(&kind, line),
            event => self.block(event, line).into_iter().collect(),
        }
    }

    fn block(&mut self, event: Event, line: usize) -> Option<Block> {
        let block = match event {
            Event::Start(Tag::Paragraph) => self.content(Until::End).into_block(),
            Event::Start(Tag::Heading { level, .. }) => self.heading(level, line),
            Event::Start(Tag::List(start)) => self.list(start, line),
            Event::Start(Tag::BlockQuote(_)) => self.quote(line),
            Event::Start(Tag::Table(columns)) => self.table(&columns, line),
            Event::Start(Tag::HtmlBlock) => {
                self.html_block(line);
                None
            }
            Event::Start(tag @ Tag::FootnoteDefinition(_)) => {
                // (read already)
                self.skip(tag.to_end());
                None
            }
            Event::Start(tag) => {
                warn!("Line {line}: Something here can't be converted; leaving it out");
                self.skip(tag.to_end());
                None
            }
            Event::Rule => Some(Block::thematic_break()),
            // (the rest only comes in something that started)
            _ => None,
        };
        block.map(|block| block.at_line(line))
    }

    /// A list or quote that is in too many others, as a paragraph
    fn flattened(&mut self) -> Option<Block> {
        Content::Text(self.inlines()).into_block()
    }

    /// The quote that just started. None if there is nothing in it
    fn quote(&mut self, line: usize) -> Option<Block> {
        if self.depth == MAX_NESTED {
            warn!("Line {line}: A quote in {MAX_NESTED} lists or quotes is made a paragraph");
            return self.flattened();
        }
        self.depth += 1;
        let mut blocks = vec![];
        while let Some((event, line)) = self.events.next() {
            if matches!(event, Event::End(_)) {
                break;
            }
            blocks.extend(self.blocks(event, line));
        }
        self.depth -= 1;
        (!blocks.is_empty()).then(|| Block::quote(blocks))
    }

    /// The code block that just started, or what the caller makes of it
    fn code_block(&mut self, kind: &CodeBlockKind, line: usize) -> Vec<Block> {
        let mut code = String::new();
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Text(text) => code.push_str(&text),
                _ => break,
            }
        }
        let code = CodeBlock {
            info: match kind {
                CodeBlockKind::Fenced(info) => info,
                CodeBlockKind::Indented => "",
            },
            code: &code,
            line,
        };
        (self.hook)(&code)
            .unwrap_or_else(|| vec![Block::code(code.language(), code.code).at_line(line)])
    }

    /// The table that just started. Markdown's always have a header row, so one with nothing in it
    /// is taken for none
    fn table(&mut self, columns: &[Alignment], line: usize) -> Option<Block> {
        let columns = columns.iter().map(|column| match column {
            Alignment::Center => HorizontalAlignment::Center,
            Alignment::Right => HorizontalAlignment::Right,
            Alignment::Left | Alignment::None => HorizontalAlignment::Left,
        });
        let mut header = None;
        let mut rows = vec![];
        while let Some((event, line)) = self.events.next() {
            match event {
                Event::Start(Tag::TableHead) => {
                    let cells = self.cells();
                    if cells.iter().any(|cell| !cell.is_empty()) {
                        header = Some(TableRow::new(cells).at_line(line));
                    }
                }
                Event::Start(Tag::TableRow) => {
                    rows.push(TableRow::new(self.cells()).at_line(line));
                }
                // the table's own
                _ => break,
            }
        }
        if header.is_none() && rows.is_empty() {
            return None;
        }
        Block::table(columns, header, rows)
            .inspect_err(|error| warn!("Line {line}: Leaving out a table: {error}"))
            .ok()
    }

    /// The cells of the row that just started
    fn cells(&mut self) -> Vec<Vec<Inline>> {
        let mut cells = vec![];
        while let Some((Event::Start(Tag::TableCell), _)) = self.events.next() {
            cells.push(self.inlines());
        }
        cells
    }

    /// The image that just started, whose text is its alt text. None if it has no address
    fn image(&mut self, path: &str, title: &str, line: usize) -> Option<Image> {
        let mut alt = String::new();
        let mut depth = 0;
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) if depth == 0 => break,
                Event::End(_) => depth -= 1,
                Event::Text(text) | Event::Code(text) => alt.push_str(&text),
                Event::SoftBreak | Event::HardBreak => alt.push(' '),
                Event::InlineHtml(html) if is_line_break(&html) => alt.push(' '),
                _ => {}
            }
        }
        if path.is_empty() {
            warn!("Line {line}: An image has no address; leaving it out");
            return None;
        }
        Some(Image {
            path: image_path(&self.options.image_directory, path),
            alt: Some(alt).filter(|alt| !alt.is_empty()),
            title: title.to_string(),
            line,
        })
    }

    /// The contents of a paragraph, or of a list item that has none
    fn content(&mut self, until: Until) -> Content {
        let mut before = vec![];
        if let Some((Event::Start(Tag::Image { .. }), _)) = self.events.peek()
            && let Some((
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }),
                line,
            )) = self.events.next()
        {
            let image = self.image(&dest_url, &title, line);
            let is_alone = match self.events.peek() {
                Some((event, _)) => ends_text(event),
                None => true,
            };
            match image {
                Some(image) if is_alone => {
                    if until == Until::End {
                        self.events.next();
                    }
                    return Content::Image(Box::new(image.into_block()));
                }
                image => before.extend(image.map(Image::into_inline)),
            }
        }
        Content::Text(self.text(before, until).0)
    }

    /// The list that just started; a numbered one has the number it starts with
    fn list(&mut self, start: Option<u64>, line: usize) -> Option<Block> {
        if self.depth == MAX_NESTED {
            warn!("Line {line}: A list in {MAX_NESTED} lists or quotes is made a paragraph");
            return self.flattened();
        }
        self.depth += 1;
        let mut items = vec![];
        while let Some((event, line)) = self.events.next() {
            match event {
                Event::Start(Tag::Item) => {
                    items.push(self.item().at_line(line));
                }
                // the list's own
                _ => break,
            }
        }
        self.depth -= 1;
        Some(match start {
            // (Markdown's numbers have nine digits at most, so they fit)
            Some(start) => Block::numbered_list(i32::try_from(start).unwrap_or(1), items),
            None => Block::list(items),
        })
    }

    /// The list item that just started. Its text is its first paragraph, which isn't in one if
    /// there are no blank lines in the list
    fn item(&mut self) -> ListItem {
        let mut is_checked = self.checkbox();
        let mut text = vec![];
        let mut blocks = vec![];
        loop {
            let is_first = text.is_empty() && blocks.is_empty();
            match self.content(Until::Block) {
                Content::Text(inlines) if is_first => text = inlines,
                content => blocks.extend(content.into_block()),
            }
            let is_first = text.is_empty() && blocks.is_empty();
            let Some((event, line)) = self.events.next() else {
                break;
            };
            match event {
                Event::End(_) => break,
                Event::Start(Tag::Paragraph) if is_first => {
                    is_checked = is_checked.or(self.checkbox());
                    match self.content(Until::End) {
                        Content::Text(inlines) => text = inlines,
                        content => blocks.extend(content.into_block()),
                    }
                }
                event => {
                    blocks.extend(self.blocks(event, line));
                }
            }
        }
        let item = ListItem::new(text, blocks);
        match is_checked {
            Some(is_checked) => item.with_checkbox(is_checked),
            None => item,
        }
    }

    /// Whether the checkbox that comes next is checked, if one does
    fn checkbox(&mut self) -> Option<bool> {
        match self.events.peek() {
            Some((Event::TaskListMarker(is_checked), _)) => {
                let is_checked = *is_checked;
                self.events.next();
                Some(is_checked)
            }
            _ => None,
        }
    }

    /// A section, or, in a list or a quote, which can't have those, only a heading. None if it's the title
    fn heading(&mut self, level: HeadingLevel, line: usize) -> Option<Block> {
        let title = self.inlines();
        let written = level as usize;
        let mut level = written;
        if self.options.first_heading_is_title {
            if level == 1 {
                let is_first = self.converted.title.is_none() && self.converted.blocks.is_empty();
                if is_first && self.depth == 0 {
                    self.converted.title = Some(title);
                    return None;
                }
                warn!("Line {line}: A # heading that isn't the title is taken for a ##");
            }
            level = level.saturating_sub(1).max(1);
        }
        level = level.saturating_add(self.options.shift_headings);
        if level > MAX_LEVEL {
            warn!("Line {line}: A heading with level {level} is taken for one with {MAX_LEVEL}");
            level = MAX_LEVEL;
        }
        Some(if self.depth == 0 {
            Block::section(level, title, [])
        } else {
            Block::heading(level, title)
        })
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

    /// The text of the paragraph or heading that just started, up to its end
    fn inlines(&mut self) -> Vec<Inline> {
        self.text(vec![], Until::End).0
    }

    /// The text of what just started, after what has been read of it, with a space between blocks if
    /// there are any in it, and whether it is no more than a paragraph
    fn text(&mut self, mut inlines: Vec<Inline>, until: Until) -> (Vec<Inline>, bool) {
        let mut is_one_paragraph = true;
        // what is open, each with what came before it
        let mut open: Vec<(Open, Vec<Inline>)> = vec![];
        // how many of those that are open aren't blocks
        let mut spans = 0;
        loop {
            if until == Until::Block
                && open.is_empty()
                && self
                    .events
                    .peek()
                    .is_some_and(|(event, _)| ends_text(event))
            {
                break;
            }
            let Some((event, line)) = self.events.next() else {
                break;
            };
            match event {
                Event::Start(Tag::HtmlBlock) => self.html_block(line),
                Event::Start(Tag::FootnoteDefinition(label)) if self.reading_notes => {
                    self.note(&label, line);
                }
                Event::Start(tag @ Tag::FootnoteDefinition(_)) => self.skip(tag.to_end()),
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) => {
                    let image = self.image(&dest_url, &title, line);
                    inlines.extend(image.map(Image::into_inline));
                }
                Event::Start(tag) => {
                    if is_block(&tag) && (tag != Tag::Paragraph || !inlines.is_empty()) {
                        is_one_paragraph = false;
                    }
                    let started = start(tag, line);
                    if !matches!(started, Open::Block) {
                        spans += 1;
                    }
                    open.push((started, std::mem::take(&mut inlines)));
                }
                Event::End(_) => {
                    let Some((ended, before)) = open.pop() else {
                        // the block's own
                        break;
                    };
                    let inside = std::mem::replace(&mut inlines, before);
                    if matches!(ended, Open::Block) {
                        if !inlines.is_empty() && !inside.is_empty() {
                            inlines.push(Inline::text(" "));
                        }
                        inlines.extend(inside);
                    } else {
                        spans -= 1;
                        if spans < MAX_SPANS || matches!(ended, Open::LeftOut) {
                            inlines.extend(ended.around(inside));
                        } else {
                            inlines.extend(inside);
                        }
                    }
                }
                Event::Text(text) => inlines.push(Inline::text(&text)),
                Event::Code(code) => inlines.push(Inline::code([Inline::text(&code)])),
                Event::SoftBreak => inlines.push(Inline::text("\n")),
                Event::HardBreak => inlines.extend([Inline::line_break(), Inline::text("\n")]),
                Event::InlineHtml(html) if is_line_break(&html) => {
                    let next = self.events.peek().map(|(event, _)| event);
                    // (at the end, a browser shows nothing for it)
                    if !matches!(next, None | Some(Event::End(_))) {
                        inlines.push(Inline::line_break());
                        if !matches!(next, Some(Event::SoftBreak | Event::HardBreak)) {
                            inlines.push(Inline::text("\n"));
                        }
                    }
                }
                Event::InlineHtml(html) => {
                    // (one warning is enough for an element)
                    if !html.starts_with("</") && !without_comments(&html).is_empty() {
                        warn!("Line {line}: HTML can't be converted; leaving out {html}");
                    }
                }
                Event::FootnoteReference(label) => {
                    inlines.extend(self.note_for(&label, line));
                }
                // (only in a caller's own events)
                Event::InlineMath(math) | Event::DisplayMath(math) => {
                    warn!("Line {line}: Math can't be converted; leaving out {math}");
                }
                // (not in the syntax that is on, or not in a paragraph or heading)
                _ => {}
            }
        }
        (inlines, is_one_paragraph)
    }
}

/// Where to stop reading text
#[derive(Clone, Copy, PartialEq)]
enum Until {
    /// At the end of what it is in, which is read too
    End,
    /// At that end, or a block, which aren't
    Block,
}

/// Whether text that isn't in a paragraph stops here
fn ends_text(event: &Event) -> bool {
    match event {
        Event::Start(Tag::HtmlBlock | Tag::FootnoteDefinition(_)) => true,
        Event::Start(tag) => is_block(tag),
        Event::End(_) | Event::Rule => true,
        _ => false,
    }
}

/// Whether this is a block, rather than something in text
fn is_block(tag: &Tag) -> bool {
    matches!(
        tag,
        Tag::Paragraph
            | Tag::Heading { .. }
            | Tag::BlockQuote(_)
            | Tag::CodeBlock(_)
            | Tag::List(_)
            | Tag::Item
            | Tag::Table(_)
            | Tag::TableHead
            | Tag::TableRow
            | Tag::TableCell
    )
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
        tag if is_block(&tag) => Open::Block,
        _ => {
            warn!("Line {line}: Something here can't be converted; leaving it out");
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
                Some(id) => Inline::cross_reference(&percent_decoded(id, ""), inlines),
                None => Inline::link(&address, inlines),
            }
            .at_line(line),
            Open::Address { address, line } => Inline::link(&address, []).at_line(line),
            // (a block's text is put in with a space before it)
            Open::Block | Open::LeftOut => return None,
        })
    }
}

/// What is in a paragraph: an image by itself is a block
enum Content {
    Text(Vec<Inline>),
    Image(Box<Block>),
}

impl Content {
    /// None if there is no text (all of it can have been left out)
    fn into_block(self) -> Option<Block> {
        match self {
            Content::Text(inlines) => (!inlines.is_empty()).then(|| Block::paragraph(inlines)),
            Content::Image(image) => Some(*image),
        }
    }
}

/// An image, before it is known whether it is by itself
struct Image {
    path: String,
    alt: Option<String>,
    title: String,
    line: usize,
}

impl Image {
    fn into_block(self) -> Block {
        let image = Block::image(&self.path, self.alt.as_deref()).at_line(self.line);
        if self.title.is_empty() {
            image
        } else {
            image.with_title([Inline::text(&self.title)])
        }
    }

    /// (A title needs a caption to be in, which text has no place for)
    fn into_inline(self) -> Inline {
        Inline::image(&self.path, self.alt.as_deref()).at_line(self.line)
    }
}

/// An image's path. In Markdown it is written as in a URL (`my%20boat.png`), and we need the file's
/// name, from the directory it is in; an address on the web stays as it is. What would mean something
/// else in a URL stays encoded too, for HTML, and DOCX decodes it
fn image_path(directory: &str, address: &str) -> String {
    if is_url(address) {
        return address.to_string();
    }
    let path = percent_decoded(address, "#?%");
    let is_absolute = path.starts_with('/') || Path::new(&path).is_absolute();
    // (this is a directory's name, and not written as in a URL)
    let directory = directory
        .replace('%', "%25")
        .replace('#', "%23")
        .replace('?', "%3F");
    match directory.trim_end_matches('/') {
        // (the root is all slashes)
        "" if directory.is_empty() || is_absolute => path,
        _ if is_absolute => path,
        directory => format!("{directory}/{path}"),
    }
}

/// Part of a URL with its `%20`s and the like as the characters they stand for, except for these, or
/// as it is if that isn't text
fn percent_decoded(encoded: &str, except: &str) -> String {
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        let digits = after
            .get(..2)
            .filter(|digits| byte == b'%' && digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok());
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(decoded) if !except.as_bytes().contains(&decoded) => {
                bytes.push(decoded);
                rest = &after[2..];
            }
            _ => {
                bytes.push(byte);
                rest = after;
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| encoded.to_string())
}

/// Whether this is a URL (`https://...`, `//...`, `data:...`), and not a path. (One letter and a
/// colon is a drive)
fn is_url(address: &str) -> bool {
    address.starts_with("//")
        || address.split_once(':').is_some_and(|(scheme, _)| {
            scheme.len() > 1
                && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        })
}

/// Whether this tag is a `<br>`, which is how a table's cell has a line break
fn is_line_break(html: &str) -> bool {
    html.get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("<br"))
        && html[3..].starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace())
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

    #[rstest]
    #[case::space("", "a/my%20boat.png", "a/my boat.png")]
    #[case::two_bytes("", "caf%C3%A9.png", "caf\u{e9}.png")]
    #[case::not_digits("", "100%.png", "100%.png")]
    #[case::not_text("", "%ff.png", "%ff.png")]
    #[case::not_in_urls("", "a%23b%3fc%25d%20e.png", "a%23b%3fc%25d e.png")]
    #[case::directory("ch 1", "a%20b.png", "ch 1/a b.png")]
    #[case::directory_not_in_urls("C#/1%", "a.png", "C%23/1%25/a.png")]
    #[case::slash("ch/", "../a.png", "ch/../a.png")]
    #[case::absolute("ch", "/a.png", "/a.png")]
    #[case::root("/", "a.png", "/a.png")]
    #[case::url("ch", "https://e.org/a%20b.png", "https://e.org/a%20b.png")]
    #[case::no_scheme("ch", "//e.org/b.png", "//e.org/b.png")]
    fn test_image_path(#[case] directory: &str, #[case] address: &str, #[case] expected: &str) {
        assert_eq!(image_path(directory, address), expected);
    }
}
