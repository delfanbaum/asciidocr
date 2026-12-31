//! Inlines: text, spans, links, cross references, footnotes, images and other inline macros

use crate::scanner::link_text;
use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;

use crate::scanner::{Token, TokenType, email_address_length, width};
use crate::{errors::ParserError, scanner::Scanner};
use crate::{
    graph::metadata::{LinkText, target_and_attrs_from_token},
    graph::{
        asg::{Asg, ReferenceText},
        ids::title_for_id,
        inlines::{Inline, InlineLiteral, InlineLiteralName, InlineRef, InlineSpan},
        metadata::ElementMetadata,
        substitutions::built_in_attribute,
    },
};

use super::Parser;

/// Where the text of an `xref:id[text]` macro starts, and the text
fn xref_macro_text(token: &Token) -> (usize, &str) {
    let start = token
        .lexeme
        .find('[')
        .map_or(token.lexeme.len(), |at| at + 1);
    let inside = &token.lexeme[start..];
    (start, inside.strip_suffix(']').unwrap_or(inside))
}

/// Whether this is the start of a URL, or of a `link:` or `mailto:` macro
fn starts_url(text: &str) -> bool {
    ["http://", "https://", "link:", "mailto:"]
        .iter()
        .any(|scheme| text.starts_with(scheme))
        && !text.contains(char::is_whitespace)
}

/// Where the columns of text that is scanned by itself are in the document
struct Columns {
    /// how many there are before it
    before: usize,
    /// how long the target it starts with is as it's written, and with the values of its attributes
    target: (usize, usize),
}

impl Columns {
    fn after(before: usize) -> Self {
        Columns {
            before,
            target: (0, 0),
        }
    }

    /// Where what starts in this column does. (Something in the target could be from an attribute,
    /// so it is all of the target)
    fn start(&self, column: usize) -> usize {
        let (written, filled_in) = self.target;
        self.before
            + match column.checked_sub(filled_in) {
                None | Some(0) => 1,
                Some(after) => written + after,
            }
    }

    /// Where what ends in this column does
    fn end(&self, column: usize) -> usize {
        let (written, filled_in) = self.target;
        self.before + written + column.saturating_sub(filled_in)
    }
}

impl Parser {
    pub(super) fn parse_inline_element_attributes(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        // kept apart from the block's metadata, which is waiting for the block to be complete
        self.inline_style = Some(token);
        Ok(())
    }

    /// Generic parser for inline spans that close themselves. A mark closes the open span of
    /// its kind, however deeply the spans inside that one are nested. A mark that can't close
    /// is text if a span of its kind is already open (so there is only ever one of each, and
    /// they can't nest without limit)
    pub(super) fn parse_inline_span(&mut self, token: Token) -> Result<(), ParserError> {
        let can_close = token.can_close;
        let mut inline = Inline::InlineSpan(InlineSpan::inline_span_from_token(token.clone()));
        // the style written before a mark (`[.role]#text#`) is that span's, if it opens one
        let style = self.inline_style.take();
        if let Inline::InlineSpan(mark) = &inline {
            let open_span = self.inline_stack.back().and_then(Inline::open_span);
            let is_open = open_span.is_some_and(|open| open.open_depth_of(mark).is_some());
            if (is_open || token.close_only)
                && let Some(style) = &style
            {
                self.parse_text(style.clone())?;
            }
        }
        if let Some(style) = style {
            inline.add_style(style);
        }
        // Only a span that is still open can be closed by, or contain, the incoming span. A newline
        // is held back as "dangling" rather than pushed as text, so after "*a*\n" the closed
        // strong span is still the last inline on the stack; treating it as open would swallow a
        // span that begins on the next line.
        if let Inline::InlineSpan(mark) = &inline
            && let Some(open_span) = self.inline_stack.back_mut().and_then(Inline::open_span_mut)
        {
            if let Some(depth) = open_span.open_depth_of(mark) {
                if !can_close {
                    return self.parse_text(token);
                }
                open_span.close_at_depth(depth, inline.locations());
                return Ok(());
            }
            if token.close_only {
                return self.parse_text(token);
            }
            // (like Asciidoctor, a newline ahead of a nested span is text in the enclosing span)
            self.push_inline(inline);
            return Ok(());
        }
        if token.close_only {
            return self.parse_text(token);
        }
        // handle newline tokens prior to constrained spans
        self.flush_newline();
        // check for any other dangling spans (otherwise they disappear!)
        self.handle_dangling_spans(false);
        self.add_inline(inline);
        Ok(())
    }

    pub(super) fn parse_link_macro(&mut self, token: Token) -> Result<(), ParserError> {
        let link = Inline::InlineRef(InlineRef::new_link_from_macro_token(token));
        self.push_inline(link);
        Ok(())
    }

    /// Whether the text of a link is being read, which can't have another link in it
    pub(super) fn in_link_text(&self) -> bool {
        self.inline_stack.iter().any(Inline::holds_open_link)
    }

    /// An email address is a link to write to it, unless it is in the text of a link already
    pub(super) fn parse_email(
        &mut self,
        mut token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        if token.lexeme.contains('{') {
            let is_set = |part: &str| {
                let name = part.split('}').next().unwrap_or_default();
                self.attribute_value(name).is_some()
            };
            let address = token
                .lexeme
                .split('{')
                .skip(1)
                .all(is_set)
                .then(|| self.fill_in_attributes(&token.lexeme))
                .filter(|address| email_address_length(address) == Some(address.len()));
            let Some(address) = address else {
                return self.parse_not_an_email(&token, asg);
            };
            token.lexeme = address.clone();
            token.literal = Some(address);
        }
        if self.in_link_text() {
            return self.parse_text(token);
        }
        self.push_inline(Inline::InlineRef(InlineRef::new_link_from_email_token(
            &token,
        )));
        Ok(())
    }

    /// What looked like an email address, but isn't one with its attributes' values in it: they and
    /// the text around them, on their own
    fn parse_not_an_email(&mut self, token: &Token, asg: &mut Asg) -> Result<(), ParserError> {
        let mut rest = token.clone();
        while !rest.lexeme.is_empty() {
            let (is_reference, end) = match rest.lexeme.find('{') {
                Some(0) => (true, rest.lexeme.find('}').map_or(1, |end| end + 1)),
                Some(at) => (false, at),
                None => (false, rest.lexeme.len()),
            };
            let (part, after) = rest.split_text_at(end);
            if is_reference {
                self.parse_attribute_reference(part, asg)?;
            } else {
                self.parse_text(part)?;
            }
            rest = after;
        }
        Ok(())
    }

    pub(super) fn parse_hyperlink(&mut self, mut token: Token) -> Result<(), ParserError> {
        // `<https://example.com>`
        if let Some(url) = token
            .lexeme
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'))
        {
            token.lexeme = url.to_string();
            token.literal = Some(token.lexeme.clone());
        }
        let link = Inline::InlineRef(InlineRef::new_link_from_token(token));
        self.push_inline(link);
        Ok(())
    }

    /// `+++<b>text</b>+++`, whose text is output as it is, or `+*text*+` (or `++*text*++`), whose
    /// text is text, without formatting
    pub(super) fn parse_inline_passthrough(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        if token.lexeme.starts_with("pass:") {
            return self.parse_pass_macro(&token, asg);
        }
        let lexeme = &token.lexeme;
        let is_raw = lexeme.len() >= 6 && lexeme.starts_with("+++") && lexeme.ends_with("+++");
        let (name, marks) = match lexeme.starts_with("++") {
            _ if is_raw => (InlineLiteralName::Raw, 3),
            true => (InlineLiteralName::Text, 2),
            false => (InlineLiteralName::Text, 1),
        };
        // like Asciidoctor, plus signs further into code are part of it (`a +*+ b`)
        if marks == 1
            && self
                .inline_stack
                .back()
                .is_some_and(Inline::is_in_code_text)
        {
            let mut text = token;
            text.make_text();
            return self.parse_text(text);
        }
        let mut inside = lexeme[marks..lexeme.len() - marks].to_string();
        if !is_raw {
            // (text can have character references in it, which these aren't)
            static REFERENCE: Lazy<Regex> = Lazy::new(|| Regex::new(r"&(#?\w+;)").unwrap());
            inside = REFERENCE.replace_all(&inside, "&amp;$1").into_owned();
        }
        let end = token.closing_bracket();
        let mut location = token.locations();
        if let Some(last) = location.last_mut() {
            (last.line, last.col) = (end.line, end.endcol);
        }
        let text = InlineLiteral::new(name, inside, location);
        let inline = match self.inline_style.take() {
            Some(style) => Inline::InlineSpan(InlineSpan::new_styled(
                text,
                ElementMetadata::new_inline_meta_from_token(style),
            )),
            None => Inline::InlineLiteral(text),
        };
        self.push_inline(inline);
        Ok(())
    }

    pub(super) fn parse_inline_anchor(&mut self, token: Token) -> Result<(), ParserError> {
        // (one whose ID refers to an attribute that isn't set)
        let id = &token.lexeme[..token.anchor_id_end()];
        if id.contains(|c: char| c == '{' || c.is_whitespace()) {
            return self.parse_text(token);
        }
        self.push_inline(Inline::InlineRef(InlineRef::new_anchor_from_token(token)));
        Ok(())
    }

    /// Adds an inline after the text before it (including the newline that ended the line before,
    /// which is text, not the inline's), inside whatever it's in (`` `link:x[y]` ``,
    /// `*see http://x.com*`, `*a footnote:[b]*`), if anything
    pub(super) fn push_inline(&mut self, inline: Inline) {
        self.flush_newline();
        self.add_inline(inline);
    }

    /// Adds the newline held back at the end of the last line, now that there is more text
    fn flush_newline(&mut self) {
        let Some(newline_token) = self.dangling_newline.take() else {
            return;
        };
        // a list item's text doesn't start with the newline before it
        if self.inline_stack.is_empty() && self.in_principal_text() {
            return;
        }
        let newline = Inline::InlineLiteral(InlineLiteral::new_text_from_token(&newline_token));
        let in_markup = self
            .inline_stack
            .back()
            .is_some_and(|inline| inline.is_unclosed());
        if self.lists.in_description_list() && !in_markup {
            // on its own, since the text after it may turn out to be the next term
            self.inline_stack.push_back(newline);
        } else {
            self.add_inline(newline);
        }
    }

    /// Whether this is the text right after a list item's marker, not a block attached to it
    fn in_principal_text(&self) -> bool {
        self.lists
            .get(self.block_stack.len())
            .is_some_and(|scope| scope.principal_open)
    }

    /// Adds an inline to the markup that is still open, or else to the text so far
    fn add_inline(&mut self, inline: Inline) {
        let after_term_newline = self.lists.in_description_list();
        match (self.inline_stack.back_mut(), &inline) {
            (Some(Inline::InlineSpan(span)), _) if span.open => span.add_inline(inline),
            (Some(Inline::InlineRef(reference)), _) if reference.open => {
                reference.add_inline(inline)
            }
            (Some(last @ Inline::InlineLiteral(_)), _)
                if after_term_newline && last.is_newline() =>
            {
                self.inline_stack.push_back(inline)
            }
            (Some(Inline::InlineLiteral(last)), Inline::InlineLiteral(literal))
                if last.is_continued_by(literal) =>
            {
                last.combine_literals(literal.clone())
            }
            _ => self.inline_stack.push_back(inline),
        }
    }

    pub(super) fn parse_inline_image_macro(&mut self, token: Token) -> Result<(), ParserError> {
        let (target, metadata) = target_and_attrs_from_token(&token)?;
        let target = self.image_target(token.line, target);
        self.push_inline(Inline::InlineRef(InlineRef::new_inline_image(
            target,
            metadata,
            token.locations(),
        )));
        Ok(())
    }

    pub(super) fn parse_footnote_macro(&mut self, token: Token) -> Result<(), ParserError> {
        self.push_inline(Inline::InlineSpan(InlineSpan::inline_span_from_token(
            token,
        )));
        Ok(())
    }

    pub(super) fn parse_passthrough_inline_macro(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        // (the poem it may be in goes on after it)
        self.mode_around_passthrough = self
            .open_parse_after_as_text_type
            .replace(token.token_type())
            .filter(|mode| *mode == TokenType::QuoteVerseBlock);
        Ok(())
    }

    /// Whether a macro is waiting for its `]`
    pub(super) fn in_open_macro(&self) -> bool {
        self.open_parse_after_as_text_type == Some(TokenType::PassthroughInlineMacro)
            || self.inline_stack.iter().any(Inline::holds_open_macro)
    }

    pub(super) fn parse_inline_macro_close(&mut self, token: Token) -> Result<(), ParserError> {
        if let Some(TokenType::PassthroughInlineMacro) = self.open_parse_after_as_text_type {
            self.open_parse_after_as_text_type = self.mode_around_passthrough.take()
        } else if !self
            .inline_stack
            .back_mut()
            .is_some_and(|inline| inline.close_open_macro(&token))
        {
            self.push_inline(Inline::InlineLiteral(InlineLiteral::new_text_from_token(
                &token,
            )));
        }
        Ok(())
    }

    /// attribute references become literals, but we need to replace them with the appropriate
    /// values from the document header first
    pub(super) fn parse_attribute_reference(
        &mut self,
        mut token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        // the "{attribute}"
        let attribute_ref = token.text();
        let attribute_target: &str = &attribute_ref[1..attribute_ref.len() - 1];
        // update the token value
        if let Some(value) = self.attribute_value(attribute_target) {
            // a built-in attribute that is a character reference is one in the text too
            let is_reference = value.starts_with("&#")
                && built_in_attribute(&attribute_target.to_lowercase()) == Some(value.as_str());
            if is_reference {
                token.endcol = token.startcol + width(&value) - 1;
                token.literal = Some(value);
                return self.parse_charref(token);
            }
            let passthrough = self
                .document_attributes
                .passthrough(&attribute_target.to_lowercase());
            if self.parse_value(&value, passthrough, &token, asg)? {
                return Ok(());
            }
            // update the ending col, adding the new value and then subtracting one because of
            // indexing
            token.endcol = token.startcol + width(&value) - 1;
            token.literal = Some(value);
        } else {
            warn!(
                "Line {}: Missing document attribute: {}",
                token.line, attribute_target
            );
        }
        // then add it as literal text
        self.parse_text(token)?;
        Ok(())
    }

    pub(super) fn parse_cross_reference(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let is_macro = token.lexeme.starts_with("xref:");
        // like Asciidoctor, one in a link's text is text
        if is_macro && self.in_link_text() {
            return self.parse_text(token);
        }
        let mut reference = InlineRef::new_xref_from_token(&token);
        reference.directory = self.file_directory();
        let (text, start) = if is_macro {
            let (start, inside) = xref_macro_text(&token);
            if link_text::has_named_attributes(inside) {
                let link = LinkText::from_token(&token, |text| self.fill_in_attributes(text));
                reference.metadata = link.metadata;
                (link.text, link.start)
            } else {
                (inside.to_string(), start)
            }
        } else {
            let text = InlineRef::xref_text(&token).unwrap_or_default();
            let start = token.lexeme.len() - text.len() - 2;
            (text, start)
        };
        // the text (`<<id,the *A* section>>`) is parsed like a link macro's, into the open xref,
        // which then closes
        reference.open = !text.is_empty();
        let has_text = reference.open;
        self.push_inline(Inline::InlineRef(reference));
        if !has_text {
            return Ok(());
        }
        // (the text can start on a later line than the reference)
        let before = &token.lexeme[..start];
        let columns = match before.rfind('\n') {
            Some(newline) => width(&before[newline + 1..]),
            None => token.startcol - 1 + width(before),
        };
        self.parse_reference_text(
            &text,
            token.line + before.matches('\n').count(),
            Columns::after(columns),
            asg,
        )?;
        self.parse_inline_macro_close(token.closing_bracket())
    }

    /// An attribute reference with the rest of a URL or a link's text after it
    /// (`{url}/a[text]`), which is a link if the attribute has the start of a URL
    pub(super) fn parse_attribute_link(
        &mut self,
        mut token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let (line, offset) = (token.line, token.startcol - 1);
        let (target, text) = token
            .lexeme
            .split_at(token.lexeme.find('[').unwrap_or(token.lexeme.len()));
        let end = target.find('}').map_or(target.len(), |end| end + 1);
        let (reference, path) = target.split_at(end);
        let is_url = self
            .attribute_value(&reference[1..end - 1])
            .is_some_and(|value| starts_url(&format!("{value}{path}")));
        if is_url && !self.in_link_text() {
            let url = self.fill_in_attributes(target);
            // (one that still has a reference in it would be read as this again)
            if starts_url(&url) && !url.contains('{') {
                let link = format!("{url}{text}");
                // one with attributes is parsed as it's written, target and all
                if let Some(Ok(first)) = Scanner::new_fragment(&link).next()
                    && first.token_type() == TokenType::LinkMacroWithAttributes
                    && first.lexeme == link
                {
                    token.token_type = first.token_type();
                    return self.parse_link_with_attributes(token, asg);
                }
                let columns = Columns {
                    before: offset,
                    target: (width(target), width(&url)),
                };
                return self.parse_reference_text(&link, line, columns, asg);
            }
        }
        // it isn't: the attribute's value, then text
        let mut value = token.clone();
        value.token_type = TokenType::AttributeReference;
        value.lexeme = reference.to_string();
        value.literal = None;
        value.endcol = token.startcol + width(reference) - 1;
        self.parse_attribute_reference(value, asg)?;
        let mut rest = token.clone();
        rest.make_text();
        let mut start = end;
        if path.is_empty() {
            // the bracket by itself, so that it isn't read as the start of an attribute list
            rest.lexeme = "[".to_string();
            rest.literal = Some("[".to_string());
            rest.startcol += width(&token.lexeme[..start]);
            rest.endcol = rest.startcol;
            start += 1;
            self.token_into(rest, asg)?;
        }
        self.parse_reference_text(
            &token.lexeme[start..],
            line,
            Columns::after(offset + width(&token.lexeme[..start])),
            asg,
        )
    }

    /// Parses the text of a link or cross reference that was scanned whole, into the open
    /// reference. It starts on this line
    fn parse_reference_text(
        &mut self,
        text: &str,
        line: usize,
        columns: Columns,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        // a `]` in a reference's text is text, unless it closes a macro in there: the reference's
        // own isn't part of its text
        let in_reference = self.in_link_text();
        let mut open_macros = 0;
        for result in Scanner::new_fragment(text) {
            let mut token = result.map_err(ParserError::Scanner)?;
            match token.token_type() {
                TokenType::Eof => continue,
                TokenType::LinkMacro
                | TokenType::FootnoteMacro
                | TokenType::PassthroughInlineMacro => open_macros += 1,
                TokenType::InlineMacroClose if open_macros > 0 => open_macros -= 1,
                TokenType::InlineMacroClose if in_reference => token.make_text(),
                _ => {}
            }
            // the text is scanned as if it started a line, but nothing in it starts a block, or is
            // a comment or an include, which are only that at the start of a line of the document
            if token.token_type().is_text_in_link_text() {
                token.make_text();
            }
            if token.line == 1 {
                token.startcol = columns.start(token.startcol);
                token.endcol = columns.end(token.endcol);
            }
            token.update_token_loc_offsets_by(line, 0);
            self.token_into(token, asg)?;
        }
        Ok(())
    }

    /// A link with attributes (`https://example.com[text,role=x]`), or whose text ends in the `^`
    /// that opens it in a new window
    pub(super) fn parse_link_with_attributes(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let LinkText {
            text,
            start,
            query,
            metadata,
        } = LinkText::from_token(&token, |attributes| self.fill_in_attributes(attributes));
        let mut link = token.clone();
        if let Some((target, rest)) = token.lexeme.split_once('[') {
            link.lexeme = format!("{}[{rest}", self.fill_in_attributes(target));
        }
        self.push_inline(Inline::InlineRef(InlineRef::new_link_with_attributes(
            &link, query, metadata,
        )));
        self.parse_reference_text(
            &text,
            token.line,
            Columns::after(token.startcol - 1 + width(&token.lexeme[..start])),
            asg,
        )?;
        self.parse_inline_macro_close(token.closing_bracket())
    }

    /// Cross references show a block's reference text (`reftext=`, or an anchor's
    /// `[[id,text]]`) rather than its title. It can have formatting and attribute references, so
    /// it is parsed, with the attributes' values at the end of the document
    pub(super) fn add_reference_texts(
        &self,
        asg: &mut Asg,
        inline_texts: Vec<ReferenceText>,
    ) -> Result<(), ParserError> {
        for ReferenceText { id, text, line } in
            asg.reference_texts().into_iter().chain(inline_texts)
        {
            let text = self.parse_apart(&text, line)?;
            asg.set_reference_text(id, text);
        }
        Ok(())
    }

    /// Finds the IDs of what cross references give the title of (`<<Section title>>`)
    pub(super) fn resolve_titles(&self, asg: &mut Asg) -> Result<(), ParserError> {
        let mut titles = HashMap::new();
        for (title, line) in asg.unresolved_titles() {
            let text = title_for_id(&self.parse_apart(&title, line)?);
            titles.insert(title, text);
        }
        if !titles.is_empty() {
            asg.resolve_titles(&titles);
        }
        Ok(())
    }

    /// Parses text that isn't part of the document's own, with formatting and attribute references
    fn parse_apart(&self, text: &str, line: usize) -> Result<Vec<Inline>, ParserError> {
        let mut parser = Parser::new_no_target_resolution(self.origin_directory.clone());
        parser.document_attributes = self.document_attributes.clone();
        parser.line = line;
        // (the parser adds blocks to a graph, but this text is only inlines)
        let mut unused = Asg::new();
        for result in Scanner::new_fragment(text) {
            let mut token = result.map_err(ParserError::Scanner)?;
            if token.token_type() == TokenType::Eof {
                continue;
            }
            // like Asciidoctor, only formatting and replacements apply: nothing in it
            // starts a block, includes a file, or is a macro
            if token.token_type().is_text_in_reference_text() {
                token.make_text();
            }
            token.update_token_loc_offsets_by(line, 0);
            parser.token_into(token, &mut unused)?;
        }
        parser.close_all_inlines();
        Ok(parser.inline_stack.into_iter().collect())
    }

    /// Makes text of what is still open at the end of text that isn't part of a paragraph's
    pub(super) fn close_all_inlines(&mut self) {
        while self.inline_stack.iter().any(Inline::is_unclosed) {
            self.handle_dangling_spans(true);
        }
    }

    /// Adds a callout in a listing or a literal block. Anywhere else, or after a backslash, it's
    /// text
    pub(super) fn parse_code_callout(&mut self, mut token: Token) -> Result<(), ParserError> {
        if !matches!(
            self.open_parse_after_as_text_type,
            Some(TokenType::SourceBlock | TokenType::LiteralBlock)
        ) {
            return self.parse_text(token);
        }
        if let Some(Inline::InlineLiteral(text)) = self.inline_stack.back_mut()
            && text.value().ends_with('\\')
        {
            text.remove_from_end(1);
            return self.pass_text_through(token);
        }
        if let Some(value) = self.document_attributes.get("icons")
            && value == "true"
            && let Some(Inline::InlineLiteral(last_literal)) = self.inline_stack.back_mut()
        {
            // when we're using icons, the comment markup ahead of the callout goes away
            last_literal.strip_trailing_comment_markup();
        }
        // `<!--1-->`, whose comment markup is text
        let mut comment_end = None;
        if token.lexeme.starts_with("<!--") {
            let (open, rest) = token.split_text_at("<!--".len());
            let (number, close) = rest.split_text_at(rest.lexeme.len() - "-->".len());
            self.pass_text_through(open)?;
            comment_end = Some(close);
            token.lexeme = number.lexeme;
            (token.startcol, token.endcol) = (number.startcol, number.endcol);
        }
        let number = token.lexeme.trim_matches(['<', '>']);
        let number = if number == "." {
            // the next one in this block, whose text is all waiting here
            let callouts = self
                .inline_stack
                .iter()
                .filter(|inline| inline.is_callout());
            (callouts.count() + 1).to_string()
        } else {
            number.to_string()
        };
        token.literal = Some(format!("<{number}>"));
        self.inline_stack
            .push_back(Inline::InlineSpan(InlineSpan::inline_span_from_token(
                token,
            )));
        match comment_end {
            Some(close) => self.pass_text_through(close),
            None => Ok(()),
        }
    }

    pub(super) fn parse_text(&mut self, mut token: Token) -> Result<(), ParserError> {
        // like Asciidoctor, the indentation of a list item's lines is not part of its text (a
        // paragraph's, or an attached paragraph's, is): its lazy lines, or the line after a term
        // that ends its line
        if (self.dangling_newline.is_some() || self.inline_stack.is_empty())
            && self.in_principal_text()
        {
            let text = token.text();
            let indent = text.len() - text.trim_start().len();
            if indent == text.len() {
                // nothing but indentation; the line's text is in the tokens that follow
                return Ok(());
            }
            if indent > 0 {
                token.literal = Some(text[indent..].to_string());
                token.startcol += width(&text[..indent]);
            }
        }
        self.push_inline(Inline::InlineLiteral(InlineLiteral::new_text_from_token(
            &token,
        )));
        Ok(())
    }

    pub(super) fn pass_text_through(&mut self, token: Token) -> Result<(), ParserError> {
        // text inside an inline passthrough macro is kept apart from regular text, as it must not
        // be escaped when output
        let raw = matches!(
            self.open_parse_after_as_text_type,
            Some(TokenType::PassthroughInlineMacro)
        );
        self.push_inline(Inline::InlineLiteral(if raw {
            InlineLiteral::new_raw_from_token(&token)
        } else {
            InlineLiteral::new_text_from_token_pass(&token)
        }));
        Ok(())
    }

    pub(super) fn parse_charref(&mut self, mut token: Token) -> Result<(), ParserError> {
        // some characters stay as written in code (unlike in Asciidoctor, which replaces them):
        // a curly quote, a copyright sign or an arrow (`x => y`) changes the code
        if ["'", "(C)", "(R)", "(TM)", "=>", "->", "<-", "<="].contains(&token.lexeme.as_str())
            && let Some(span) = self.inline_stack.back().and_then(Inline::open_span)
            && span.is_in_code()
        {
            token.literal = Some(token.lexeme.clone());
            return self.parse_text(token);
        }
        self.push_inline(Inline::InlineLiteral(
            InlineLiteral::new_charref_from_token(&token),
        ));
        Ok(())
    }

    pub(super) fn add_text_to_last_inline(&mut self, token: Token) {
        self.add_inline(Inline::InlineLiteral(InlineLiteral::new_text_from_token(
            &token,
        )));
    }

    /// Makes the last span that is still open text. With `links_too`, a link macro still waiting
    /// for its `]` counts (at the end of a paragraph; in the middle of one, the link may close yet)
    pub(super) fn handle_dangling_spans(&mut self, links_too: bool) {
        // look for the last span in the stack
        if let Some(open_span_idx) = self.inline_stack.iter().rposition(|inline| {
            if links_too {
                inline.is_unclosed()
            } else {
                inline.is_open()
            }
        }) {
            let mut open_span = self.inline_stack.remove(open_span_idx).unwrap();
            // without a closing mark, the span's markup is just text, which goes in front of
            // whatever the span held
            let mut children = open_span.unclosed_as_text();
            // put the inlines into the stack at the relevant position
            while let Some(child) = children.pop_back() {
                self.inline_stack.insert(open_span_idx, child);
            }

            // consolidate any resultant or remaining adjacent literals, but never merge
            // passthrough (raw) content with text, since text is escaped and passthroughs aren't
            let mut temp_stack: Vec<Inline> = vec![];
            while let Some(inline) = self.inline_stack.pop_front() {
                if let (Some(Inline::InlineLiteral(last_in_stack)), Inline::InlineLiteral(literal)) =
                    (temp_stack.last_mut(), &inline)
                    && last_in_stack.can_merge_with(literal)
                {
                    last_in_stack.combine_literals(literal.clone());
                } else {
                    temp_stack.push(inline);
                }
            }
            self.inline_stack = temp_stack.into();
        }
    }
}
