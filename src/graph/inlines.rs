//! Inline elements: text, formatting, links and line breaks

use super::references::{Documents, other_document, xref_target};
use core::panic;
use std::path::PathBuf;
use std::{
    collections::{HashMap, VecDeque},
    fmt::Display,
};

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

use super::{
    NodeTypes, asg::ReferenceText, location::Location, metadata::ElementMetadata,
    substitutions::CHARREF_MAP,
};
use crate::scanner::{Token, TokenType, width};

/// Inlines enum containing literals, spans, and references (the latter not implemented)
#[derive(Serialize, Clone, Debug)]
#[serde(untagged)]
#[non_exhaustive]
pub enum Inline {
    /// Formatted text, or another inline element that contains inlines (a footnote)
    InlineSpan(InlineSpan),
    /// A link, cross reference or inline image
    InlineRef(InlineRef),
    /// Text
    InlineLiteral(InlineLiteral),
    /// A forced line break (a `+` at the end of a line)
    InlineBreak(LineBreak),
}

impl Display for Inline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Inline::InlineSpan(_) => write!(f, "InlineSpan"),
            Inline::InlineRef(_) => write!(f, "InlineRef"),
            Inline::InlineLiteral(_) => write!(f, "InlineLiteral"),
            Inline::InlineBreak(_) => write!(f, "InlineBreak"),
        }
    }
}

impl PartialEq for Inline {
    fn eq(&self, other: &Self) -> bool {
        match self {
            Inline::InlineSpan(span) => match other {
                Inline::InlineSpan(other_span) => {
                    span.variant == other_span.variant && span.node_form == other_span.node_form
                }
                _ => false,
            },
            Inline::InlineRef(_) => matches!(other, Inline::InlineRef(_)),
            Inline::InlineLiteral(_) => matches!(other, Inline::InlineLiteral(_)),
            Inline::InlineBreak(_) => matches!(other, Inline::InlineBreak(_)),
        }
    }
}

impl Inline {
    /// Gives a span the style written before it (`[.role]`)
    pub(crate) fn add_style(&mut self, style: Token) {
        if let Inline::InlineSpan(span) = self {
            span.style = Some(InlineLiteral::new_text_from_token(&style));
        }
        self.add_metadata(ElementMetadata::new_inline_meta_from_token(style));
    }

    /// Whether this is text that ends with a newline
    pub(crate) fn ends_with_newline(&self) -> bool {
        matches!(self, Inline::InlineLiteral(text) if text.value.ends_with('\n'))
    }

    /// Where the inline starts and ends in the source
    pub fn locations(&self) -> Vec<Location> {
        match &self {
            Inline::InlineSpan(span) => span.location.clone(),
            Inline::InlineRef(iref) => iref.location.clone(),
            Inline::InlineLiteral(lit) => lit.location.clone(),
            Inline::InlineBreak(linebreak) => linebreak.location.clone(),
        }
    }

    /// Whether this is a macro still waiting for its closing `]`: a footnote, or a link macro
    /// (but not a bare URL, which is also a link)
    pub(crate) fn is_open_macro(&self) -> bool {
        match self {
            Inline::InlineRef(iref) => iref.open,
            Inline::InlineSpan(span) => span.variant == InlineSpanVariant::Footnote && span.open,
            _ => false,
        }
    }

    /// Whether this is a macro still waiting for its `]`, or an open span with one inside
    pub(crate) fn holds_open_macro(&self) -> bool {
        self.is_open_macro()
            || matches!(
                self,
                Inline::InlineSpan(span)
                    if span.open && span.inlines.iter().any(Inline::holds_open_macro)
            )
    }

    /// Whether this is a link still taking its text, or an open span with one inside
    pub(crate) fn holds_open_link(&self) -> bool {
        match self {
            Inline::InlineRef(iref) => iref.open,
            Inline::InlineSpan(span) => {
                span.open && span.inlines.iter().any(Inline::holds_open_link)
            }
            _ => false,
        }
    }

    /// The open span that this is, or that is directly inside this link's text, if any
    pub(crate) fn open_span(&self) -> Option<&InlineSpan> {
        match self {
            Inline::InlineSpan(span) if span.open => Some(span),
            Inline::InlineRef(iref) if iref.open => iref.inlines.last()?.open_span(),
            _ => None,
        }
    }

    /// [`open_span`](Self::open_span), to change it
    pub(crate) fn open_span_mut(&mut self) -> Option<&mut InlineSpan> {
        match self {
            Inline::InlineSpan(span) if span.open => Some(span),
            Inline::InlineRef(iref) if iref.open => iref.inlines.last_mut()?.open_span_mut(),
            _ => None,
        }
    }

    /// Closes the innermost macro still open here (a link or a footnote, which may be in a span, or
    /// in each other), at its `]`. Returns whether there was one
    pub(crate) fn close_open_macro(&mut self, bracket: &Token) -> bool {
        let is_macro = self.is_open_macro();
        let (inlines, location) = match self {
            Inline::InlineSpan(span) if span.open => (&mut span.inlines, &mut span.location),
            Inline::InlineRef(iref) if iref.open => (&mut iref.inlines, &mut iref.location),
            _ => return false,
        };
        let in_child = inlines
            .last_mut()
            .is_some_and(|child| child.close_open_macro(bracket));
        if in_child || !is_macro {
            return in_child;
        }
        // spans left open inside it are text
        *inlines = unclosed_to_text(std::mem::take(inlines));
        *location = Location::reconcile(location.clone(), bracket.locations());
        match self {
            Inline::InlineSpan(span) => span.open = false,
            Inline::InlineRef(iref) => iref.open = false,
            _ => {}
        }
        true
    }

    /// Whether this is code that is still open and has text in it, or an open span with some inside
    pub(crate) fn is_in_code_text(&self) -> bool {
        match self {
            Inline::InlineSpan(span) if span.open => {
                (matches!(span.variant, InlineSpanVariant::Code) && !span.inlines.is_empty())
                    || span.inlines.last().is_some_and(Inline::is_in_code_text)
            }
            Inline::InlineRef(iref) if iref.open => {
                iref.inlines.last().is_some_and(Inline::is_in_code_text)
            }
            _ => false,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        match self {
            Inline::InlineSpan(span) => span.open,
            _ => false,
        }
    }

    /// Whether this is markup still waiting to be closed: an open span, or a link macro waiting
    /// for its `]`. At the end of a paragraph, such markup is text.
    pub(crate) fn is_unclosed(&self) -> bool {
        match self {
            Inline::InlineSpan(span) => span.open,
            Inline::InlineRef(iref) => iref.open,
            _ => false,
        }
    }

    /// Used for checking if a given inline is just a literal "\n"
    pub(crate) fn is_newline(&self) -> bool {
        match self {
            Inline::InlineLiteral(lit) => lit.value == *"\n",
            _ => false,
        }
    }

    /// Whether this is a callout in code
    pub(crate) fn is_callout(&self) -> bool {
        matches!(self, Inline::InlineSpan(span) if span
            .metadata
            .as_ref()
            .is_some_and(|metadata| metadata.roles.iter().any(|role| role == "conum")))
    }

    /// The inline's text, without any formatting
    pub fn extract_values_to_string(&self) -> String {
        match &self {
            Inline::InlineLiteral(literal) => literal.value.clone(),
            Inline::InlineSpan(span) => {
                let mut values = String::new();
                for inline in &span.inlines {
                    values.push_str(&inline.extract_values_to_string())
                }
                values
            }
            Inline::InlineRef(iref) => {
                let mut values = String::new();
                for inline in &iref.inlines {
                    values.push_str(&inline.extract_values_to_string())
                }
                values
            }
            Inline::InlineBreak(_) => String::new(), // has no value
        }
    }

    pub(crate) fn extract_child_inlines(&mut self) -> VecDeque<Inline> {
        match &self {
            Inline::InlineSpan(span) => span.extract_span_inlines(),
            Inline::InlineRef(ref_) => ref_.inlines.clone().into(),
            Inline::InlineBreak(_) | Inline::InlineLiteral(_) => {
                // This really shouldn't ever be called
                let mut v = VecDeque::new();
                v.push_front(self.clone());
                v
            }
        }
    }

    pub(crate) fn produce_literal_from_self(&mut self) -> String {
        match &self {
            Inline::InlineRef(iref) => iref.markup.clone(),
            Inline::InlineSpan(span) if !span.markup.is_empty() => span.markup.clone(),
            Inline::InlineSpan(span) => {
                let mut literal = match span.variant {
                    InlineSpanVariant::Strong => "*".to_string(),
                    InlineSpanVariant::Emphasis => "_".to_string(),
                    InlineSpanVariant::Mark => "#".to_string(),
                    InlineSpanVariant::Code => "`".to_string(),
                    InlineSpanVariant::Superscript => "^".to_string(),
                    InlineSpanVariant::Subscript => "~".to_string(),
                    InlineSpanVariant::Footnote => "".to_string(),
                };
                if span.node_form == InlineSpanForm::Unconstrained {
                    literal = literal
                        .chars()
                        .flat_map(|c| std::iter::repeat_n(c, 2))
                        .collect::<String>();
                }
                literal
            }
            _ => unreachable!(),
        }
    }

    /// The children of a span that was never closed, with the span's markup characters put back in
    /// front of them as text: without a closing mark, the opening one was never markup at all.
    /// Markup that was never closed (a span, or a link macro), as what it was all along: its
    /// markup is text, in front of what it held. A URL followed by a `[` that never closes
    /// (`http://x.com[ y`) is a bare link, and the `[` is text, as in Asciidoctor.
    pub(crate) fn unclosed_as_text(&mut self) -> VecDeque<Inline> {
        if let Inline::InlineRef(iref) = self
            && iref.open
            && let Some(url) = iref.markup.strip_suffix('[')
            && !iref.markup.starts_with("link:")
        {
            let bracket_location = iref.location.clone();
            let link = Inline::InlineRef(InlineRef::new(
                InlineRefVariant::Link,
                url.to_string(),
                iref.location.clone(),
            ));
            let mut pieces = VecDeque::from([link]);
            let mut text = VecDeque::from(std::mem::take(&mut iref.inlines));
            match text.front_mut() {
                Some(Inline::InlineLiteral(literal))
                    if matches!(literal.name, InlineLiteralName::Text) =>
                {
                    literal.prepend_to_value("[".to_string(), bracket_location);
                }
                _ => text.push_front(Inline::InlineLiteral(InlineLiteral::new(
                    InlineLiteralName::Text,
                    "[".to_string(),
                    bracket_location,
                ))),
            }
            pieces.extend(text);
            return pieces;
        }
        self.children_with_markup_as_text()
    }

    pub(crate) fn children_with_markup_as_text(&mut self) -> VecDeque<Inline> {
        let mut markup = self.produce_literal_from_self();
        let mut locations = self.locations();
        if let Inline::InlineSpan(span) = self
            && let Some(style) = &span.style
        {
            markup.insert_str(0, &style.value);
            locations = Location::reconcile(style.location.clone(), locations);
        }
        let mut children = self.extract_child_inlines();
        match children.front_mut() {
            Some(Inline::InlineLiteral(literal))
                if matches!(literal.name, InlineLiteralName::Text) =>
            {
                literal.prepend_to_value(markup, locations);
            }
            _ => {
                // the markup is as wide as it is long, and starts where the span starts
                let mut location = locations;
                location.truncate(1);
                if let Some(start) = location.first().cloned() {
                    let mut end = start.clone();
                    end.col += markup.chars().count().saturating_sub(1);
                    location = vec![start, end];
                }
                children.push_front(Inline::InlineLiteral(InlineLiteral::new(
                    InlineLiteralName::Text,
                    markup,
                    location,
                )));
            }
        }
        children
    }

    /// Says what line this is on, if it has no better place (see [`build`](super::build))
    pub(super) fn set_line(&mut self, line: usize) {
        let location = vec![Location::new(line, 1, vec![])];
        match self {
            Inline::InlineSpan(span) => span.location = location,
            Inline::InlineRef(iref) => iref.location = location,
            Inline::InlineLiteral(literal) => literal.location = location,
            Inline::InlineBreak(line_break) => line_break.location = location,
        }
    }

    pub(crate) fn add_metadata(&mut self, metadata: ElementMetadata) {
        match self {
            Inline::InlineSpan(span) => span.metadata = Some(metadata),
            _ => panic!("Invalid action: this inline does not take metadata"),
        }
    }

    /// The ID given to this inline (`[#id]*text*`, or a link's `id=`), or an anchor's (`[[id]]`), if any
    pub fn id(&self) -> Option<&str> {
        let metadata = match self {
            Inline::InlineSpan(span) => span.metadata.as_ref(),
            Inline::InlineRef(iref) if iref.variant == InlineRefVariant::Anchor => {
                return Some(&iref.target);
            }
            Inline::InlineRef(iref) if iref.variant == InlineRefVariant::Link => {
                iref.metadata.as_ref()
            }
            _ => None,
        }?;
        metadata.attributes.get("id").map(String::as_str)
    }

    /// The reference text of an anchor (`[[id,text]]`), if this is one that has it
    pub(crate) fn reference_text(&self) -> Option<ReferenceText> {
        let Inline::InlineRef(iref) = self else {
            return None;
        };
        let metadata = iref
            .metadata
            .as_ref()
            .filter(|_| iref.variant == InlineRefVariant::Anchor)?;
        Some(ReferenceText {
            id: iref.target.clone(),
            text: metadata.attributes.get("reftext")?.clone(),
            line: metadata.line.max(1),
        })
    }

    /// The inlines directly inside this one, to change them
    pub(crate) fn children_mut(&mut self) -> &mut [Inline] {
        match self {
            Inline::InlineSpan(span) => &mut span.inlines,
            Inline::InlineRef(iref) => &mut iref.inlines,
            Inline::InlineLiteral(_) | Inline::InlineBreak(_) => &mut [],
        }
    }

    /// Does this to each cross reference in this inline (itself included)
    pub(crate) fn for_each_xref(&mut self, change: &mut impl FnMut(&mut InlineRef)) {
        for child in self.children_mut() {
            child.for_each_xref(change);
        }
        if let Inline::InlineRef(iref) = self
            && iref.variant == InlineRefVariant::Xref
        {
            change(iref);
        }
    }

    /// Gives a cross reference without text the title of what it refers to, and does the same for
    /// those inside this inline
    pub(crate) fn attempt_xref_standardization(
        &mut self,
        id_hash: &HashMap<String, Vec<Inline>>,
        documents: &Documents,
    ) {
        // (before it takes a title, whose own cross references could lead back here)
        for child in self.children_mut() {
            child.attempt_xref_standardization(id_hash, documents);
        }
        if let Inline::InlineRef(iref) = self
            && matches!(iref.variant, InlineRefVariant::Xref)
        {
            if let Some((path, id)) = other_document(&iref.target) {
                if id.is_empty() && id_hash.contains_key(path) {
                    // `xref:v1.0[]`, an ID that looks like a file's name
                    iref.target = path.to_string();
                } else if documents.contains(path, &iref.directory) {
                    iref.target = id.to_string();
                } else {
                    return;
                }
            }
            if let Some(ref_text) = id_hash.get(&iref.target) {
                // an xref's own text (`<<id,text>>`) is kept; the title is for those without one
                if iref.inlines.is_empty() {
                    iref.inlines = without_ids(ref_text)
                }
            } else {
                let line = iref.first_line();
                warn!("Line {line}: Unable to find xref: {}", iref.target)
            }
        }
    }
}

/// Formatted text
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct InlineSpan {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    /// The kind of formatting
    pub variant: InlineSpanVariant,
    /// Whether the marks were single (`*a*`) or doubled (`**a**`)
    #[serde(rename = "form")]
    pub node_form: InlineSpanForm,
    /// The text inside
    pub inlines: Vec<Inline>,
    /// Attributes written before the span (`[.role]#text#`)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    location: Vec<Location>,
    #[serde(skip)]
    pub(crate) open: bool,
    /// the markup that opened the span, as written (`+` and `` ` `` are both code, e.g.), to put
    /// back as text if the span is never closed
    #[serde(skip)]
    markup: String,
    /// The style before the mark, as written, which is text if the span is never closed
    #[serde(skip)]
    style: Option<InlineLiteral>,
}

/// These inlines, with any that are still open as the text they turned out to be
fn unclosed_to_text(children: Vec<Inline>) -> Vec<Inline> {
    let mut inlines: Vec<Inline> = vec![];
    for mut inline in children {
        let pieces: VecDeque<Inline> = match &inline {
            Inline::InlineRef(iref) if iref.open => inline.unclosed_as_text(),
            // (a footnote waits for its `]`)
            Inline::InlineSpan(span)
                if span.open && span.variant != InlineSpanVariant::Footnote =>
            {
                inline.unclosed_as_text()
            }
            _ => VecDeque::from([inline]),
        };
        for piece in pieces {
            if let (Some(Inline::InlineLiteral(last)), Inline::InlineLiteral(literal)) =
                (inlines.last_mut(), &piece)
                && last.can_merge_with(literal)
            {
                last.combine_literals(literal.clone());
            } else {
                inlines.push(piece);
            }
        }
    }
    inlines
}

impl InlineSpan {
    pub(crate) fn new(
        variant: InlineSpanVariant,
        node_form: InlineSpanForm,
        location: Vec<Location>,
    ) -> Self {
        InlineSpan {
            name: "span".to_string(),
            node_type: NodeTypes::Inline,
            variant,
            node_form,
            inlines: vec![],
            metadata: None,
            location,
            open: true,
            markup: String::new(),
            style: None,
        }
    }

    pub(crate) fn inline_span_from_token(token: Token) -> Self {
        let markup = token.lexeme.clone();
        let mut span = Self::span_from_token(token);
        span.markup = markup;
        span
    }

    /// A span for a style that isn't on a mark, but on text without formatting (`[.role]+text+`)
    pub(crate) fn new_styled(text: InlineLiteral, style: ElementMetadata) -> Self {
        let mut span = Self::new(
            InlineSpanVariant::Mark,
            InlineSpanForm::Constrained,
            text.location.clone(),
        );
        span.open = false;
        span.metadata = Some(style);
        span.inlines.push(Inline::InlineLiteral(text));
        span
    }

    fn span_from_token(token: Token) -> Self {
        match token.token_type() {
            TokenType::Strong => Self::new(
                InlineSpanVariant::Strong,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::Emphasis => Self::new(
                InlineSpanVariant::Emphasis,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::Monospace => Self::new(
                InlineSpanVariant::Code,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::Mark => Self::new(
                InlineSpanVariant::Mark,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::Superscript => Self::new(
                InlineSpanVariant::Superscript,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::Subscript => Self::new(
                InlineSpanVariant::Subscript,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            // Unconstrained variants
            TokenType::UnconstrainedStrong => Self::new(
                InlineSpanVariant::Strong,
                InlineSpanForm::Unconstrained,
                token.locations(),
            ),
            TokenType::UnconstrainedEmphasis => Self::new(
                InlineSpanVariant::Emphasis,
                InlineSpanForm::Unconstrained,
                token.locations(),
            ),
            TokenType::UnconstrainedMonospace => Self::new(
                InlineSpanVariant::Code,
                InlineSpanForm::Unconstrained,
                token.locations(),
            ),
            TokenType::UnconstrainedMark => Self::new(
                InlineSpanVariant::Mark,
                InlineSpanForm::Unconstrained,
                token.locations(),
            ),
            TokenType::FootnoteMacro => Self::new(
                InlineSpanVariant::Footnote,
                InlineSpanForm::Constrained,
                token.locations(),
            ),
            TokenType::CodeCallout => {
                let metadata = ElementMetadata::new_with_role("conum".into(), token.line);
                let mut code_span = Self::new(
                    InlineSpanVariant::Strong,
                    InlineSpanForm::Constrained,
                    token.locations(),
                );
                code_span.metadata = Some(metadata);
                code_span
                    .inlines
                    .push(Inline::InlineLiteral(InlineLiteral::new(
                        InlineLiteralName::Text,
                        format!("({})", &token.text()[1..token.text().len() - 1]),
                        token.locations(),
                    )));
                // complete as it is: there is no closing markup to wait for
                code_span.open = false;
                code_span
            }
            _ => {
                panic!("Invalid action: tried to create an inline span from an invalid token type")
            }
        }
    }

    /// The span open directly inside this one (or inside a link that is), if any
    fn open_child(&self) -> Option<&InlineSpan> {
        self.inlines.last().and_then(Inline::open_span)
    }

    /// How deeply the open span that `mark` would close is nested (0 for this span), if there
    /// is one. A mark inside a footnote doesn't close a span around the footnote
    pub(crate) fn open_depth_of(&self, mark: &InlineSpan) -> Option<usize> {
        let mut found = None;
        let mut next = Some(self);
        let mut depth = 0;
        while let Some(span) = next {
            if span.variant == InlineSpanVariant::Footnote {
                found = None;
            } else if span.variant == mark.variant && span.node_form == mark.node_form {
                found = Some(depth);
            }
            next = span.open_child();
            depth += 1;
        }
        found
    }

    /// Whether this open span is code, or has a code span open inside it
    pub(crate) fn is_in_code(&self) -> bool {
        self.variant == InlineSpanVariant::Code
            || self.open_child().is_some_and(InlineSpan::is_in_code)
    }

    /// Closes the span nested this deeply (see [`open_depth_of`](Self::open_depth_of)), with
    /// the closing mark's location
    pub(crate) fn close_at_depth(&mut self, depth: usize, mark_locations: Vec<Location>) {
        self.location = Location::reconcile(self.location.clone(), mark_locations.clone());
        if depth == 0 {
            self.open = false;
            self.unclosed_children_to_text();
        } else if let Some(child) = self.inlines.last_mut().and_then(Inline::open_span_mut) {
            child.close_at_depth(depth - 1, mark_locations);
        }
    }

    pub(crate) fn add_inline(&mut self, inline: Inline) {
        // update the locations
        self.location = Location::reconcile(self.location.clone(), inline.locations());
        // a link macro inside the span takes what follows, until its `]`
        if let Some(Inline::InlineRef(last_ref)) = self.inlines.last_mut()
            && last_ref.open
        {
            last_ref.add_inline(inline);
            return;
        }
        if let Some(Inline::InlineSpan(last_span)) = self.inlines.last_mut() {
            if last_span.open {
                last_span.add_inline(inline);
            } else {
                self.inlines.push(inline);
            }
        } else {
            // combine literals if necessary
            if let Inline::InlineLiteral(new_literal) = &inline
                && let Some(Inline::InlineLiteral(prior_literal)) = self.inlines.last_mut()
                && prior_literal.can_merge_with(new_literal)
            {
                prior_literal.add_text_from_inline_literal(inline);
                return;
            }
            self.inlines.push(inline);
        }
    }

    /// A span or link macro still open when the span around it closes (`*a _b*`,
    /// `` `see link:x[y` ``) was never closed: its markup and text are text, as in Asciidoctor
    pub(crate) fn unclosed_children_to_text(&mut self) {
        self.inlines = unclosed_to_text(std::mem::take(&mut self.inlines));
    }

    // extracts the inlines inside the span, closing any open (dangling) spans that may be
    // inside of it
    fn extract_span_inlines(&self) -> VecDeque<Inline> {
        let mut children = VecDeque::new();
        for inline in self.inlines.iter() {
            // handle any open spans
            if inline.is_unclosed() {
                let mut working_inline = inline.clone();
                let inline_children = working_inline.children_with_markup_as_text();
                children.extend(inline_children);
            } else {
                children.push_back(inline.clone());
            }
        }
        children
    }
}

/// The kinds of formatting
#[derive(Serialize, PartialEq, Eq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum InlineSpanVariant {
    /// `*strong*`
    Strong,
    /// `_emphasis_`
    Emphasis,
    /// `` `code` ``
    Code,
    /// `#highlighted#`
    Mark,
    /// `^superscript^`
    Superscript,
    /// `~subscript~`
    Subscript,
    /// `footnote:[text]`
    Footnote,
}

/// Whether formatting marks are single or doubled
#[derive(Serialize, PartialEq, Eq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum InlineSpanForm {
    /// Single marks, at the edges of words
    Constrained,
    /// Doubled marks, which work inside words too
    Unconstrained,
}

/// A reference to something else
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct InlineRef {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    /// Which kind of reference
    pub variant: InlineRefVariant,
    /// The URL, the ID referred to, or the image's path
    pub target: String,
    /// The link's or reference's text
    pub inlines: Vec<Inline>,
    /// Attributes of the reference, such as an image's size
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    location: Vec<Location>,
    /// Whether the ref still takes the text that follows it: only a link macro does, until its
    /// closing `]`. A bare URL, an xref or an image is complete as soon as it is scanned.
    #[serde(skip)]
    pub(crate) open: bool,
    /// the markup that opened a link macro, as written (`link:x.html[`), to put back as text if
    /// the macro is never closed
    #[serde(skip)]
    markup: String,
    /// The directory (from the main document's) of the file a cross reference is in, which the
    /// paths of other documents can be from
    #[serde(skip)]
    pub(crate) directory: PathBuf,
}

impl InlineRef {
    pub(super) fn new(variant: InlineRefVariant, target: String, location: Vec<Location>) -> Self {
        InlineRef {
            name: "ref".to_string(),
            node_type: NodeTypes::Inline,
            variant,
            target,
            inlines: vec![],
            metadata: None,
            location,
            open: false,
            markup: String::new(),
            directory: PathBuf::new(),
        }
    }

    /// The line it starts on
    pub(crate) fn first_line(&self) -> usize {
        self.location.first().map_or(0, |start| start.line)
    }

    /// An xref (`<<id>>`, `<<id,text>>` or `xref:id[text]`): its target is the ID, or another
    /// document's path (see [`references`](super::references)). The parser adds its text
    pub(crate) fn new_xref_from_token(token: &Token) -> Self {
        let (written, is_macro) = match token.lexeme.strip_prefix("xref:") {
            Some(rest) => (rest.split('[').next().unwrap_or(rest), true),
            None => {
                let inner = token.lexeme.trim_start_matches('<').trim_end_matches('>');
                (inner.split(',').next().unwrap_or(inner), false)
            }
        };
        // (a title can go on on the next line)
        let target = xref_target(&written.replace('\n', " "), is_macro);
        InlineRef::new(InlineRefVariant::Xref, target, token.locations())
    }

    /// The text an xref token gives its reference (`<<id,the text>>`), without the whitespace it
    /// starts with, as in Asciidoctor; `None` if it gives none
    pub(crate) fn xref_text(token: &Token) -> Option<String> {
        let text = token.text();
        let inner = &text[2..text.len() - 2];
        inner
            .split_once(',')
            .map(|(_, text)| text.trim_start().to_string())
    }

    pub(crate) fn new_link_from_macro_token(token: Token) -> Self {
        let markup = token.text();
        let mut target = markup.clone();
        target.pop(); // remove trailing '['
        // the `link:` macro name, when the target isn't a URL by itself
        if let Some(stripped) = target.strip_prefix("link:") {
            target = stripped.to_string();
        }
        InlineRef {
            open: true,
            markup,
            ..InlineRef::new(InlineRefVariant::Link, target, token.locations())
        }
    }

    /// A link to write to an email address, which it shows
    pub(crate) fn new_link_from_email_token(token: &Token) -> Self {
        InlineRef {
            inlines: vec![Inline::InlineLiteral(InlineLiteral::new_text_from_token(
                token,
            ))],
            ..InlineRef::new(
                InlineRefVariant::Link,
                format!("mailto:{}", token.lexeme),
                token.locations(),
            )
        }
    }

    /// A link that has attributes, open for the parser to add its text to. The `query` goes at the
    /// end of its target
    pub(crate) fn new_link_with_attributes(
        token: &Token,
        query: Option<String>,
        metadata: Option<ElementMetadata>,
    ) -> Self {
        let markup = token.lexeme.split_inclusive('[').next().unwrap_or_default();
        let target = markup.trim_end_matches('[');
        let mut target = target.strip_prefix("link:").unwrap_or(target).to_string();
        if let Some(query) = query {
            target.push(if target.contains('?') { '&' } else { '?' });
            target.push_str(&query);
        }
        InlineRef {
            open: true,
            metadata,
            markup: markup.to_string(),
            ..InlineRef::new(InlineRefVariant::Link, target, token.locations())
        }
    }

    /// An anchor: `[[id]]` or `[[id,reference text]]`, or `anchor:id[reference text]`
    pub(crate) fn new_anchor_from_token(token: Token) -> Self {
        let markup = token.text();
        let macro_form = markup.strip_prefix("anchor:");
        let (id, text) = match macro_form {
            Some(rest) => rest
                .strip_suffix(']')
                .and_then(|rest| rest.split_once('['))
                .unwrap_or((rest, "")),
            None => {
                let inside = markup.trim_start_matches('[').trim_end_matches(']');
                inside.split_once(',').unwrap_or((inside, ""))
            }
        };
        let text = text.trim().replace("\\]", "]");
        let metadata = (!text.is_empty()).then(|| ElementMetadata {
            attributes: HashMap::from([("reftext".to_string(), text)]),
            inline_metadata: true,
            location: token.locations(),
            line: token.line,
            ..Default::default()
        });
        InlineRef {
            metadata,
            markup: markup.clone(),
            ..InlineRef::new(InlineRefVariant::Anchor, id.to_string(), token.locations())
        }
    }

    /// What this anchor says about a block, if it is the block's
    pub(crate) fn into_block_metadata(self) -> ElementMetadata {
        let line = self.location.first().map_or(1, |start| start.line);
        let mut metadata = self.metadata.unwrap_or_else(|| ElementMetadata {
            location: self.location,
            line,
            ..Default::default()
        });
        metadata.inline_metadata = false;
        metadata.attributes.insert("id".to_string(), self.target);
        metadata
    }

    pub(crate) fn new_link_from_token(token: Token) -> Self {
        let target = token.text();
        InlineRef::new(InlineRefVariant::Link, target, token.locations())
    }

    pub(crate) fn new_inline_image(
        target: String,
        metadata: Option<ElementMetadata>,
        location: Vec<Location>,
    ) -> Self {
        if metadata.is_some() {
            InlineRef {
                name: "ref".to_string(),
                node_type: NodeTypes::Inline,
                variant: InlineRefVariant::Image,
                target,
                inlines: vec![],
                metadata,
                location,
                open: false,
                markup: String::new(),
                directory: PathBuf::new(),
            }
        } else {
            InlineRef::new(InlineRefVariant::Image, target, location)
        }
    }

    /// Adds an inline to the reference's text, inside the span that is open there, if any
    pub(crate) fn add_inline(&mut self, inline: Inline) {
        match (self.inlines.last_mut(), &inline) {
            (Some(Inline::InlineSpan(span)), _) if span.open => span.add_inline(inline),
            (Some(Inline::InlineLiteral(last)), Inline::InlineLiteral(literal))
                if last.is_continued_by(literal) =>
            {
                last.combine_literals(literal.clone())
            }
            _ => self.inlines.push(inline),
        }
    }
}

/// The kinds of reference
#[derive(Serialize, PartialEq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum InlineRefVariant {
    /// A link to a URL
    Link,
    /// A cross reference to an ID in the document
    Xref,
    /// An inline image
    Image,
    /// A place that cross references can go to (`[[id]]`): its target is the ID
    Anchor,
}

/// A run of text
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct InlineLiteral {
    /// How the text is to be output
    pub name: InlineLiteralName,
    #[serde(rename = "type")]
    node_type: NodeTypes, // always "string"
    value: String,
    location: Vec<Location>,
}

impl InlineLiteral {
    pub(crate) fn new(name: InlineLiteralName, value: String, location: Vec<Location>) -> Self {
        InlineLiteral {
            name,
            node_type: NodeTypes::String,
            value,
            location,
        }
    }

    /// This literal with other text
    pub(crate) fn with_value(&self, value: String) -> Self {
        InlineLiteral {
            value,
            ..self.clone()
        }
    }

    pub(crate) fn new_text_from_token(token: &Token) -> Self {
        InlineLiteral::new(InlineLiteralName::Text, token.text(), token.locations())
    }

    pub(crate) fn new_charref_from_token(token: &Token) -> Self {
        InlineLiteral::new(InlineLiteralName::Charref, token.text(), token.locations())
    }

    /// Passes the lexeme through, e.g., when we're in a source or literal block
    pub(crate) fn new_text_from_token_pass(token: &Token) -> Self {
        InlineLiteral::new(
            InlineLiteralName::Text,
            token.lexeme.clone(),
            token.locations(),
        )
    }

    /// Text that was passed through an inline passthrough macro (e.g., `pass:[<b>text</b>]`), which
    /// backends output as is.
    pub(crate) fn new_raw_from_token(token: &Token) -> Self {
        InlineLiteral::new(
            InlineLiteralName::Raw,
            token.lexeme.clone(),
            token.locations(),
        )
    }

    /// Whether the other literal's text can simply be appended to this one. Passthrough text only
    /// merges with other passthrough text, because backends output it as is while escaping
    /// everything else.
    pub(crate) fn can_merge_with(&self, other: &InlineLiteral) -> bool {
        matches!(self.name, InlineLiteralName::Raw) == matches!(other.name, InlineLiteralName::Raw)
    }

    /// Whether the other literal is more of this one's text. Character references stay on their own
    pub(crate) fn is_continued_by(&self, other: &InlineLiteral) -> bool {
        self.name == other.name && self.name != InlineLiteralName::Charref
    }

    /// Add test from inline literals; should only really be used in reconciling multi-line spans
    pub(crate) fn add_text_from_inline_literal(&mut self, inline: Inline) {
        match inline {
            Inline::InlineLiteral(ref literal) => self.value.push_str(&literal.value),
            _ => panic!("Can't add test from this kind of inline: {:?}", inline),
        }
        self.location = Location::reconcile(self.location.clone(), inline.locations().clone());
    }

    /// The text of each line, with the newline before it (`"a\nb"` is `"a"` and `"\nb"`)
    fn split_before_newlines(&self) -> Vec<InlineLiteral> {
        let (Some(start), Some(end)) = (self.location.first(), self.location.last()) else {
            return vec![self.clone()];
        };
        let place = |line, col| Location::new(line, col, start.file.clone());
        let mut lines = self.value.split('\n');
        let first = lines.next().unwrap_or_default();
        let mut line = start.line;
        // where the newline that ends the line is
        let mut newline_col = start.col + first.chars().count();
        let first_end = place(line, newline_col.saturating_sub(1).max(1));
        let mut split = vec![InlineLiteral::new(
            self.name.clone(),
            first.to_string(),
            vec![start.clone(), first_end],
        )];
        for text in lines {
            let newline = place(line, newline_col);
            let width = text.chars().count();
            line += 1;
            newline_col = width + 1;
            split.push(InlineLiteral::new(
                self.name.clone(),
                format!("\n{text}"),
                vec![newline, place(line, width.max(1))],
            ));
        }
        if let Some(last) = split.last_mut()
            && let Some(last_end) = last.location.last_mut()
        {
            *last_end = end.clone();
        }
        split
    }

    /// Splits off the text after the last newline, i.e., the text on this literal's last line
    /// (the term of a description list item, say, whose line the `::` ends). The newline is
    /// dropped. Returns `None` if the text has no newline.
    pub(crate) fn split_off_last_line(&mut self) -> Option<InlineLiteral> {
        let newline_idx = self.value.rfind('\n')?;
        let (Some(start), Some(end)) = (self.location.first(), self.location.last()) else {
            return None;
        };
        let (start, end) = (start.clone(), end.clone());
        let last_line = self.value.split_off(newline_idx + 1);
        self.value.truncate(newline_idx);
        // the text before the newline now ends a line earlier, at its last character
        let end_col = match self.value.rfind('\n') {
            Some(idx) => self.value[idx + 1..].chars().count(),
            None => (start.col + self.value.chars().count()).saturating_sub(1),
        };
        self.location = vec![
            start,
            Location::new(end.line.saturating_sub(1), end_col.max(1), end.file.clone()),
        ];
        // and the last line starts at its first column
        let last_line_start = Location::new(end.line, 1, end.file.clone());
        Some(InlineLiteral::new(
            self.name.clone(),
            last_line,
            vec![last_line_start, end],
        ))
    }

    /// Drops the whitespace the text starts with (the indentation of its line), and moves its
    /// start location past it
    pub(crate) fn trim_start(&mut self) {
        self.trim_start_of(char::is_whitespace);
    }

    /// Like `trim_start`, for only the characters that `trim` picks
    pub(crate) fn trim_start_of(&mut self, trim: impl Fn(char) -> bool) {
        let indent = self.value.len() - self.value.trim_start_matches(trim).len();
        if indent > 0 {
            // (columns count characters, not bytes)
            let columns = width(&self.value[..indent]);
            self.value.drain(..indent);
            if let Some(start) = self.location.first_mut() {
                start.col += columns;
            }
        }
    }

    pub(crate) fn combine_literals(&mut self, inline: InlineLiteral) {
        self.value.push_str(&inline.value());
        self.location = Location::reconcile(self.location.clone(), inline.location.clone());
    }

    /// Drops up to `count` characters from the end of the text, and returns how many it dropped
    pub(crate) fn remove_from_end(&mut self, count: usize) -> usize {
        let removed = (0..count).filter_map(|_| self.value.pop()).count();
        if let Some(end) = self.location.last_mut() {
            end.col = end.col.saturating_sub(removed).max(1);
        }
        removed
    }

    /// Drops the newline the text starts with, if it does, so that it starts on the next line
    pub(crate) fn remove_leading_newline(&mut self) {
        if self.value.starts_with('\n') {
            self.value.remove(0);
            if let Some(start) = self.location.first_mut() {
                start.line += 1;
                start.col = 1;
            }
        }
    }

    /// Drops the first character of the text, and moves its start location past it
    pub(crate) fn remove_first_character(&mut self) {
        if !self.value.is_empty() {
            self.value.remove(0);
            if let Some(start) = self.location.first_mut() {
                start.col += 1;
            }
        }
    }

    /// Drops the comment markup (`//`, `#`, `--` or `;;`) that ends this text, which is how code
    /// callouts are usually introduced (e.g., `int x; // <1>`)
    pub(crate) fn strip_trailing_comment_markup(&mut self) {
        static TRAILING_COMMENT: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"(?://|#|--|;;)[ \t]*$").unwrap());
        self.value = TRAILING_COMMENT.replace(&self.value, "").to_string();
    }

    pub(crate) fn prepend_to_value(&mut self, value: String, value_locations: Vec<Location>) {
        // add the value
        self.value.insert_str(0, &value);
        // update the locations
        self.location = Location::reconcile(self.location.clone(), value_locations);
    }

    /// The text
    pub fn value(&self) -> String {
        self.value.clone()
    }

    #[cfg_attr(not(feature = "docx"), allow(dead_code))]
    pub(crate) fn value_or_refd_char(&self) -> String {
        // In HTML these just get passed through, but for certain outputs we want to do replacements. This
        // is obviously an incomplete table.
        if matches!(self.name, InlineLiteralName::Charref) {
            let charrefs = CHARREF_MAP.lock().unwrap();
            match charrefs.get(&self.value) {
                Some(entity) => entity.to_string(),
                None => self.value.clone(),
            }
        } else {
            self.value.clone()
        }
    }
}

/// How a run of text is to be output
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum InlineLiteralName {
    /// Plain text, to be escaped as the output needs
    Text,
    /// A character reference (e.g., `&#8217;`), already in its output form for HTML
    Charref,
    /// Passthrough text, to be output as written
    Raw,
}

/// A forced line break
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct LineBreak {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes, // always "string"
    location: Vec<Location>,
}

impl LineBreak {
    pub(crate) fn new_from_token(token: Token) -> Self {
        LineBreak::new(token.locations())
    }

    pub(super) fn new(location: Vec<Location>) -> Self {
        LineBreak {
            name: "linebreak".to_string(),
            node_type: NodeTypes::Inline,
            location,
        }
    }
}

/// Puts a line break at the end of every line of the text (as `[%hardbreaks]` does), but not of a
/// footnote's
pub(crate) fn add_hard_breaks(inlines: &mut Vec<Inline>) {
    let mut broken: Vec<Inline> = vec![];
    for mut inline in std::mem::take(inlines) {
        match &mut inline {
            Inline::InlineSpan(span) if span.variant != InlineSpanVariant::Footnote => {
                add_hard_breaks(&mut span.inlines)
            }
            Inline::InlineRef(iref) => add_hard_breaks(&mut iref.inlines),
            Inline::InlineLiteral(literal)
                if literal.name == InlineLiteralName::Text && literal.value.contains('\n') =>
            {
                for line in literal.split_before_newlines() {
                    if line.value.is_empty() {
                        continue;
                    }
                    // (a line can have a break of its own)
                    if line.value.starts_with('\n')
                        && !matches!(broken.last(), Some(Inline::InlineBreak(_)))
                    {
                        let newline = line.location.first().cloned();
                        broken.push(Inline::InlineBreak(LineBreak::new(
                            newline.into_iter().cycle().take(2).collect(),
                        )));
                    }
                    broken.push(Inline::InlineLiteral(line));
                }
                continue;
            }
            _ => {}
        }
        broken.push(inline);
    }
    *inlines = broken;
}

/// The inlines without any footnotes, however deeply they're nested
pub(crate) fn without_footnotes(inlines: &[Inline]) -> Vec<Inline> {
    inlines
        .iter()
        .filter(|inline| !is_footnote(inline))
        .cloned()
        .map(|mut inline| {
            match &mut inline {
                Inline::InlineSpan(span) => span.inlines = without_footnotes(&span.inlines),
                Inline::InlineRef(iref) => iref.inlines = without_footnotes(&iref.inlines),
                _ => {}
            }
            inline
        })
        .collect()
}

/// Inlines without the IDs in them, for text that is shown a second time (a title in a cross
/// reference, or in the table of contents), as an ID can only be in one place
pub(crate) fn without_ids(inlines: &[Inline]) -> Vec<Inline> {
    let mut without = vec![];
    for mut inline in inlines.iter().cloned() {
        match &mut inline {
            Inline::InlineRef(iref) if iref.variant == InlineRefVariant::Anchor => continue,
            Inline::InlineSpan(span) => {
                span.inlines = without_ids(&span.inlines);
                if let Some(metadata) = &mut span.metadata
                    && metadata.attributes.remove("id").is_some()
                    && metadata.roles.is_empty()
                    && span.variant == InlineSpanVariant::Mark
                {
                    // the mark was only there for the ID, so without it this is plain text
                    without.append(&mut span.inlines);
                    continue;
                }
            }
            Inline::InlineRef(iref) => {
                iref.inlines = without_ids(&iref.inlines);
                if let Some(metadata) = &mut iref.metadata {
                    metadata.attributes.remove("id");
                }
            }
            _ => {}
        }
        without.push(inline);
    }
    without
}

/// Takes the anchor from the end of a title (`Title [[id]]`), with the space before it, if there
/// is one. (Like Asciidoctor, not one in the macro form, or without a space.)
pub(crate) fn take_title_anchor(title: &mut Vec<Inline>) -> Option<InlineRef> {
    let [before @ .., Inline::InlineRef(anchor)] = title.as_mut_slice() else {
        return None;
    };
    if anchor.variant != InlineRefVariant::Anchor || !anchor.markup.starts_with("[[") {
        return None;
    }
    let is_first = before.len() == 1;
    let Some(Inline::InlineLiteral(text)) = before.last_mut() else {
        return None;
    };
    let trimmed = text.value.trim_end_matches(' ');
    let spaces = text.value.len() - trimmed.len();
    if spaces == 0 || (is_first && trimmed.is_empty()) {
        return None;
    }
    text.value = trimmed.to_string();
    if let Some(end) = text.location.last_mut() {
        end.col = end.col.saturating_sub(spaces);
    }
    let nothing_left = text.value.is_empty();
    let anchor = title.pop();
    if nothing_left {
        title.pop();
    }
    match anchor {
        Some(Inline::InlineRef(anchor)) => Some(anchor),
        _ => None,
    }
}

fn is_footnote(inline: &Inline) -> bool {
    matches!(inline, Inline::InlineSpan(span) if span.variant == InlineSpanVariant::Footnote)
}

#[cfg(test)]
mod tests {

    use crate::graph::metadata::target_and_attrs_from_token;
    use crate::scanner::{Token, TokenType};

    use super::*;
    use rstest::rstest;

    #[test]
    fn xref_from_token() {
        let reference = "<<foo>>".to_string();
        let token = Token {
            token_type: TokenType::CrossReference,
            lexeme: reference.clone(),
            literal: Some(reference),
            line: 1,
            startcol: 1,
            endcol: 1,
            file_stack: vec![],
            can_close: true,
            close_only: false,
            is_indented: false,
        };
        let inline = InlineRef::new_xref_from_token(&token);
        assert_eq!(inline.variant, InlineRefVariant::Xref);
        assert_eq!(inline.target, "foo".to_string());
    }

    #[test]
    fn image_from_token() {
        let token = Token::new_default(
            TokenType::InlineImageMacro,
            "image:path/to/img.png[]".to_string(),
            Some("image:path/to/img.png[]".to_string()),
            1,
            1,
            23,
        );
        let (target, metadata) = target_and_attrs_from_token(&token).unwrap();
        let img_ref = InlineRef::new_inline_image(target, metadata, token.locations());
        assert_eq!(img_ref.target, "path/to/img.png".to_string())
    }

    #[test]
    fn image_from_token_title() {
        let token = Token::new_default(
            TokenType::InlineImageMacro,
            "image:path/to/img.png[title=Pause]".to_string(),
            Some("image:path/to/img.png[title=Pause]".to_string()),
            1,
            1,
            23,
        );
        let (target, metadata) = target_and_attrs_from_token(&token).unwrap();
        let img_ref = InlineRef::new_inline_image(target, metadata, token.locations());
        assert_eq!(img_ref.target, "path/to/img.png".to_string());
        assert!(img_ref.metadata.is_some());
        if let Some(metadata) = img_ref.metadata {
            assert!(metadata.inline_metadata);
            assert_eq!(
                metadata.attributes.get("title").unwrap(),
                &"Pause".to_string()
            )
        }
    }

    #[rstest]
    #[case::nbsp("&nbsp;", " ")]
    #[case::mdash("&mdash;", "—")]
    #[case::ndash("&ndash;", "–")]
    #[case::sect("&sect;", "§")]
    #[case::dollar("&dollar;", "$")]
    #[case::amp("&amp;", "&")]
    #[case::gt("&gt;", ">")]
    #[case::lt("&lt;", "<")]
    #[case::equals("&equals;", "=")]
    #[case::plus("&plus;", "+")]
    #[case::ellipsis("&#8230;&#8203;", "…\u{200b}")]
    fn test_value_or_refd_char(#[case] entity: &str, #[case] replacement: &str) {
        let inline = InlineLiteral::new(
            InlineLiteralName::Charref,
            entity.into(),
            vec![Location::default(), Location::default()],
        );
        assert_eq!(inline.value_or_refd_char(), replacement)
    }

    /// "def\nmore\nTerm", from (1, 5) to (3, 4): "Term" is on line 3, and the rest ends at the
    /// end of line 2
    #[test]
    fn split_off_last_line() {
        let mut literal = InlineLiteral::new(
            InlineLiteralName::Text,
            "def\nmore\nTerm".to_string(),
            vec![Location::new(1, 5, vec![]), Location::new(3, 4, vec![])],
        );
        let last_line = literal.split_off_last_line().unwrap();
        assert_eq!(last_line.value(), "Term");
        assert_eq!(
            last_line.location,
            vec![Location::new(3, 1, vec![]), Location::new(3, 4, vec![])]
        );
        assert_eq!(literal.value(), "def\nmore");
        assert_eq!(
            literal.location,
            vec![Location::new(1, 5, vec![]), Location::new(2, 4, vec![])]
        );
    }

    #[test]
    fn split_off_last_line_without_a_newline() {
        let mut literal = InlineLiteral::new(
            InlineLiteralName::Text,
            "Term".to_string(),
            vec![Location::new(1, 1, vec![]), Location::new(1, 4, vec![])],
        );
        assert!(literal.split_off_last_line().is_none());
        assert_eq!(literal.value(), "Term");
    }

    #[test]
    fn trim_start_moves_the_start_by_characters() {
        let mut literal = InlineLiteral::new(
            InlineLiteralName::Text,
            "\u{a0}\u{3000} x".to_string(),
            vec![Location::new(1, 5, vec![]), Location::new(1, 8, vec![])],
        );
        literal.trim_start();
        assert_eq!(literal.value(), "x");
        assert_eq!(literal.location[0], Location::new(1, 8, vec![]));
    }
}
