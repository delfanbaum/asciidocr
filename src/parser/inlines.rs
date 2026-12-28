//! Inlines: text, spans, links, cross references, footnotes, images and other inline macros

use crate::scanner::link_text;
use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;

use crate::scanner::{Token, TokenType};
use crate::{errors::ParserError, scanner::Scanner};
use crate::{
    graph::metadata::{LinkText, target_and_attrs_from_token},
    graph::{
        asg::{Asg, ReferenceText},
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

/// Whether there could be a link, an image or a cross reference in an attribute's value
fn has_link(value: &str) -> bool {
    ["://", "@", "link:", "image:", "xref:", "<<"]
        .iter()
        .any(|markup| value.contains(markup))
}

impl Parser {
    pub(super) fn parse_inline_element_attributes(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        // kept apart from the block's metadata, which is waiting for the block to be complete
        self.inline_style = Some(ElementMetadata::new_inline_meta_from_token(token));
        Ok(())
    }

    /// Generic parser for inline spans that close themselves. A mark closes the open span of
    /// its kind, however deeply the spans inside that one are nested. A mark that can't close
    /// is text if a span of its kind is already open (so there is only ever one of each, and
    /// they can't nest without limit)
    pub(super) fn parse_inline_span(&mut self, token: Token) -> Result<(), ParserError> {
        let can_close = token.can_close;
        let mut inline = Inline::InlineSpan(InlineSpan::inline_span_from_token(token.clone()));
        // the style written before a mark (`[.role]#text#`) is that span's
        if let Some(style) = self.inline_style.take() {
            inline.add_metadata(style);
        }
        // Only a span that is still open can be closed by, or contain, the incoming span. A newline
        // is held back as "dangling" rather than pushed as text, so after "*a*\n" the closed
        // strong span is still the last inline on the stack; treating it as open would swallow a
        // span that begins on the next line.
        if let Some(last_inline) = self.inline_stack.back_mut()
            && last_inline.is_open()
        {
            if can_close && inline == *last_inline {
                last_inline.reconcile_locations(inline.locations());
                last_inline.close();
                self.in_inline_span = false;
                return Ok(());
            }
            if let (Inline::InlineSpan(last_span), Inline::InlineSpan(mark)) =
                (&mut *last_inline, &inline)
            {
                if let Some(depth) = last_span.open_depth_of(mark) {
                    if !can_close {
                        return self.parse_text(token);
                    }
                    last_span.close_at_depth(depth, inline.locations());
                    return Ok(());
                }
                if token.close_only {
                    return self.parse_text(token);
                }
                // Like Asciidoctor, a newline ahead of a nested span is text in the
                // enclosing span, so flush it before the nested span starts
                if let Some(newline_token) = self.dangling_newline.take() {
                    last_span.add_inline(Inline::InlineLiteral(
                        InlineLiteral::new_text_from_token(&newline_token),
                    ));
                }
                last_span.add_inline(inline);
                return Ok(());
            }
        }
        if token.close_only {
            return self.parse_text(token);
        }
        // handle newline tokens prior to constrained spans
        if let Some(newline_token) = self.dangling_newline.clone() {
            self.add_text_to_last_inline(newline_token);
            self.dangling_newline = None;
        }
        // check for any other dangling spans (otherwise they disappear!)
        self.handle_dangling_spans(false);
        self.inline_stack.push_back(inline);

        self.in_inline_span = true;
        Ok(())
    }

    pub(super) fn parse_link_macro(&mut self, token: Token) -> Result<(), ParserError> {
        let link = Inline::InlineRef(InlineRef::new_link_from_macro_token(token));
        self.push_link(link);
        Ok(())
    }

    /// Whether the text of a link is being read, which can't have another link in it
    fn in_link_text(&self) -> bool {
        self.inline_stack.iter().any(Inline::holds_open_link)
    }

    /// An email address is a link to write to it, unless it is in the text of a link already
    pub(super) fn parse_email(&mut self, token: Token) -> Result<(), ParserError> {
        if self.in_link_text() {
            return self.parse_text(token);
        }
        self.push_link(Inline::InlineRef(InlineRef::new_link_from_email_token(
            &token,
        )));
        Ok(())
    }

    pub(super) fn parse_hyperlink(&mut self, token: Token) -> Result<(), ParserError> {
        let link = Inline::InlineRef(InlineRef::new_link_from_token(token));
        self.push_link(link);
        Ok(())
    }

    /// `+++<b>text</b>+++`, whose text is output as it is, or `+*text*+` (or `++*text*++`), whose
    /// text is text, without formatting
    pub(super) fn parse_inline_passthrough(&mut self, token: Token) -> Result<(), ParserError> {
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
            Some(style) => Inline::InlineSpan(InlineSpan::new_styled(text, style)),
            None => Inline::InlineLiteral(text),
        };
        self.push_link(inline);
        Ok(())
    }

    pub(super) fn parse_inline_anchor(&mut self, token: Token) -> Result<(), ParserError> {
        self.push_link(Inline::InlineRef(InlineRef::new_anchor_from_token(token)));
        Ok(())
    }

    /// A link (or an anchor or a passthrough) goes after the text before it (including the newline that ended the line before,
    /// which is text, not the link's), inside the span it's in (`` `link:x[y]` ``,
    /// `*see http://x.com*`), if any
    fn push_link(&mut self, link: Inline) {
        if let Some(newline_token) = self.dangling_newline.take() {
            self.add_text_to_last_inline(newline_token);
        }
        if let Some(Inline::InlineSpan(span)) = self.inline_stack.back_mut()
            && span.open
        {
            span.add_inline(link);
        } else {
            self.inline_stack.push_back(link);
        }
    }

    pub(super) fn parse_inline_image_macro(&mut self, token: Token) -> Result<(), ParserError> {
        let (target, metadata) = target_and_attrs_from_token(&token)?;
        let target = self.image_target(token.line, target);
        self.inline_stack
            .push_back(Inline::InlineRef(InlineRef::new_inline_image(
                target,
                metadata,
                token.locations(),
            )));
        Ok(())
    }

    pub(super) fn parse_footnote_macro(&mut self, token: Token) -> Result<(), ParserError> {
        self.inline_stack
            .push_back(Inline::InlineSpan(InlineSpan::inline_span_from_token(
                token,
            )));
        self.in_inline_span = true;
        Ok(())
    }

    pub(super) fn parse_passthrough_inline_macro(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        self.open_parse_after_as_text_type = Some(token.token_type());
        Ok(())
    }

    /// Whether a macro is waiting for its `]`
    pub(super) fn in_open_macro(&self) -> bool {
        self.open_parse_after_as_text_type == Some(TokenType::PassthroughInlineMacro)
            || self.inline_stack.iter().any(Inline::holds_open_macro)
    }

    pub(super) fn parse_inline_macro_close(&mut self, token: Token) -> Result<(), ParserError> {
        if let Some(TokenType::PassthroughInlineMacro) = self.open_parse_after_as_text_type {
            self.open_parse_after_as_text_type = None
        } else if let Some(Inline::InlineSpan(span)) = self.inline_stack.back_mut()
            && span.open
            && span.close_open_link()
        {
            // a link macro inside a span (`` `link:x[y]` ``, or a footnote's
            // `footnote:[see link:x[y]]`) closes first; the span stays open
        } else if let Some(inline_macro_idx) = self
            .inline_stack
            .iter()
            .rposition(|inline| inline.is_open_macro())
        {
            // consolidate into the inline macro, which is then complete
            let mut inline_macro = self.inline_stack.remove(inline_macro_idx).unwrap();
            // the macro is complete, so a later `]` (or span) is not its
            match &mut inline_macro {
                Inline::InlineRef(iref) => iref.open = false,
                Inline::InlineSpan(span) => span.open = false,
                _ => {}
            }
            while self.inline_stack.len() > inline_macro_idx {
                let subsequent_inline = self.inline_stack.remove(inline_macro_idx).unwrap();
                inline_macro.push_inline(subsequent_inline);
            }
            // spans left open inside a footnote are text
            if let Inline::InlineSpan(span) = &mut inline_macro {
                span.unclosed_children_to_text();
            }
            // update the locations
            inline_macro.consolidate_locations_from_token(token);
            // add it back to the stack
            self.inline_stack.push_back(inline_macro);
            // and that the inline span is ended
            self.in_inline_span = false;
        } else {
            self.add_text_to_last_inline(token);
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
            // update the ending col, adding the new value and then subtracting one because of
            // indexing
            token.endcol = token.startcol + value.len() - 1;
            // a built-in attribute that is a character reference is one in the text too
            let is_reference = value.starts_with("&#")
                && built_in_attribute(&attribute_target.to_lowercase()) == Some(value.as_str());
            if is_reference {
                token.literal = Some(value);
                return self.parse_charref(token);
            }
            if has_link(&value) && !self.in_link_text() {
                return self.parse_links_in_value(&value, &token, asg);
            }
            token.literal = Some(value);
        } else {
            warn!("Missing document attribute: {}", attribute_target);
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
        self.push_link(Inline::InlineRef(reference));
        if !has_text {
            return Ok(());
        }
        self.parse_reference_text(&text, token.line, token.startcol - 1 + start, asg)?;
        self.parse_inline_macro_close(token.closing_bracket())
    }

    /// An attribute reference with the rest of a URL or a link's text after it
    /// (`{url}/a[text]`), which is a link if the attribute has the start of a URL
    pub(super) fn parse_attribute_link(
        &mut self,
        token: Token,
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
            let target = self.fill_in_attributes(target);
            // (one that still has a reference in it would be read as this again)
            if starts_url(&target) && !target.contains('{') {
                return self.parse_reference_text(&format!("{target}{text}"), line, offset, asg);
            }
        }
        // it isn't: the attribute's value, then text
        let mut value = token.clone();
        value.token_type = TokenType::AttributeReference;
        value.lexeme = reference.to_string();
        value.literal = None;
        value.endcol = token.startcol + reference.len() - 1;
        self.parse_attribute_reference(value, asg)?;
        let mut rest = token.clone();
        rest.make_text();
        let mut start = end;
        if path.is_empty() {
            // the bracket by itself, so that it isn't read as the start of an attribute list
            rest.lexeme = "[".to_string();
            rest.literal = Some("[".to_string());
            rest.startcol += start;
            rest.endcol = rest.startcol;
            start += 1;
            self.token_into(rest, asg)?;
        }
        self.parse_reference_text(&token.lexeme[start..], line, offset + start, asg)
    }

    /// Parses an attribute's value that has a link in it (or an image, or a reference). As in
    /// Asciidoctor, there is no formatting in one
    fn parse_links_in_value(
        &mut self,
        value: &str,
        reference: &Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let mut in_macro = false;
        for result in Scanner::new_fragment(value) {
            let mut token = result.map_err(ParserError::Scanner)?;
            match token.token_type() {
                TokenType::Eof => continue,
                TokenType::LinkMacro => in_macro = true,
                TokenType::InlineMacroClose if in_macro => in_macro = false,
                TokenType::LinkMacroWithAttributes
                | TokenType::Hyperlink
                | TokenType::Email
                | TokenType::InlineImageMacro
                | TokenType::CrossReference => {}
                _ => token.make_text(),
            }
            token.line = reference.line;
            token.startcol += reference.startcol - 1;
            token.endcol += reference.startcol - 1;
            token.file_stack.clone_from(&reference.file_stack);
            self.token_into(token, asg)?;
        }
        Ok(())
    }

    /// Parses the text of a link or cross reference that was scanned whole, into the open
    /// reference. It is on this line, with this many columns before it
    fn parse_reference_text(
        &mut self,
        text: &str,
        line: usize,
        offset: usize,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        for result in Scanner::new_fragment(text) {
            let mut token = result.map_err(ParserError::Scanner)?;
            if token.token_type() == TokenType::Eof {
                continue;
            }
            // the text is scanned as if it started a line, but nothing in it starts a block, or is
            // a comment or an include, which are only that at the start of a line of the document
            if token.is_text_in_table()
                || matches!(
                    token.token_type(),
                    TokenType::Include | TokenType::Comment | TokenType::Table
                )
            {
                token.make_text();
            }
            let cols = if token.line == 1 { offset } else { 0 };
            token.update_token_loc_offsets_by(line, cols);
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
        self.push_link(Inline::InlineRef(InlineRef::new_link_with_attributes(
            &link, query, metadata,
        )));
        self.parse_reference_text(&text, token.line, token.startcol - 1 + start, asg)?;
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
            let mut parser = Parser::new_no_target_resolution(self.origin_directory.clone());
            parser.document_attributes = self.document_attributes.clone();
            // (the parser adds blocks to a graph, but this text is only inlines)
            let mut unused = Asg::new();
            for result in Scanner::new_fragment(&text) {
                let mut token = result.map_err(ParserError::Scanner)?;
                if token.token_type() == TokenType::Eof {
                    continue;
                }
                // like Asciidoctor, only formatting and replacements apply: nothing in it
                // starts a block, includes a file, or is a macro
                if token.is_text_in_table() || token.is_text_in_reference_text() {
                    token.make_text();
                }
                token.update_token_loc_offsets_by(line, 0);
                parser.token_into(token, &mut unused)?;
            }
            while parser
                .inline_stack
                .iter()
                .any(|inline| inline.is_unclosed())
            {
                parser.handle_dangling_spans(true);
            }
            asg.set_reference_text(id, parser.inline_stack.into_iter().collect());
        }
        Ok(())
    }

    pub(super) fn parse_code_callout(&mut self, token: Token) -> Result<(), ParserError> {
        if let Some(value) = self.document_attributes.get("icons")
            && value == "true"
            && let Some(Inline::InlineLiteral(last_literal)) = self.inline_stack.back_mut()
        {
            // when we're using icons, the comment markup ahead of the callout goes away
            last_literal.strip_trailing_comment_markup();
        }
        self.inline_stack
            .push_back(Inline::InlineSpan(InlineSpan::inline_span_from_token(
                token,
            )));
        Ok(())
    }

    pub(super) fn parse_text(&mut self, mut token: Token) -> Result<(), ParserError> {
        // like Asciidoctor, the indentation of a list item's lines is not part of its text (a
        // paragraph's, or an attached paragraph's, is): its lazy lines, or the line after a term
        // that ends its line
        if (self.dangling_newline.is_some() || self.inline_stack.is_empty())
            && self
                .lists
                .get(self.block_stack.len())
                .is_some_and(|scope| scope.principal_open)
        {
            // nor does the text start with the newline before it
            if self.inline_stack.is_empty() {
                self.dangling_newline = None;
            }
            let text = token.text();
            let indent = text.len() - text.trim_start().len();
            if indent == text.len() {
                // nothing but indentation; the line's text is in the tokens that follow
                return Ok(());
            }
            if indent > 0 {
                token.literal = Some(text[indent..].to_string());
                token.startcol += indent;
            }
        }
        if let Some(newline_token) = self.dangling_newline.clone() {
            if self.lists.in_description_list() {
                // add the newline as such
                self.inline_stack.push_back(Inline::InlineLiteral(
                    InlineLiteral::new_text_from_token(&newline_token),
                ));
                // clear the newline
                self.dangling_newline = None;
                // add the new text separately
                self.inline_stack.push_back(Inline::InlineLiteral(
                    InlineLiteral::new_text_from_token(&token),
                ));
                return Ok(());
            } else {
                self.add_text_to_last_inline(newline_token);
                self.dangling_newline = None;
            }
        }
        self.add_text_to_last_inline(token);
        Ok(())
    }

    pub(super) fn pass_text_through(&mut self, token: Token) -> Result<(), ParserError> {
        if let Some(newline_token) = self.dangling_newline.clone() {
            if self.lists.in_description_list() {
                // add the newline as such
                self.inline_stack.push_back(Inline::InlineLiteral(
                    InlineLiteral::new_text_from_token(&newline_token),
                ));
                // clear the newline
                self.dangling_newline = None;
                // add the new text separately
                self.inline_stack.push_back(Inline::InlineLiteral(
                    InlineLiteral::new_text_from_token_pass(&token),
                ));
                return Ok(());
            } else {
                self.add_text_to_last_inline(newline_token);
                self.dangling_newline = None;
            }
        }
        // text inside an inline passthrough macro is kept apart from regular text, as it must not
        // be escaped when output
        let raw = matches!(
            self.open_parse_after_as_text_type,
            Some(TokenType::PassthroughInlineMacro)
        );
        self.pass_text_to_last_inline(token, raw);
        Ok(())
    }

    pub(super) fn parse_charref(&mut self, mut token: Token) -> Result<(), ParserError> {
        // some characters stay as written in code (unlike in Asciidoctor, which replaces them):
        // a curly quote, a copyright sign or an arrow (`x => y`) changes the code
        if ["'", "(C)", "(R)", "(TM)", "=>", "->", "<-", "<="].contains(&token.lexeme.as_str())
            && let Some(Inline::InlineSpan(span)) = self
                .inline_stack
                .iter()
                .rev()
                .find(|inline| inline.is_open())
            && span.is_in_code()
        {
            token.literal = Some(token.lexeme.clone());
            return self.parse_text(token);
        }
        let inline_literal = Inline::InlineLiteral(InlineLiteral::new_charref_from_token(&token));
        if let Some(newline_token) = self.dangling_newline.clone() {
            if self.lists.in_description_list() {
                // add the newline as such
                self.inline_stack.push_back(Inline::InlineLiteral(
                    InlineLiteral::new_text_from_token(&newline_token),
                ));
                // clear the newline
                self.dangling_newline = None;
                // add the new text separately
                self.inline_stack.push_back(inline_literal);
                return Ok(());
            } else {
                self.add_text_to_last_inline(newline_token);
                self.dangling_newline = None;
            }
        }
        if let Some(last_inline) = self.inline_stack.back_mut() {
            match last_inline {
                Inline::InlineSpan(span) => {
                    if self.in_inline_span {
                        span.add_inline(inline_literal);
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineRef(inline_ref) => {
                    if inline_ref.open {
                        inline_ref.inlines.push(inline_literal);
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                _ => {
                    // can't add to the back, so just add the literal
                    self.inline_stack.push_back(inline_literal)
                }
            }
        } else {
            self.inline_stack.push_back(inline_literal)
        }
        Ok(())
    }

    pub(super) fn add_text_to_last_inline(&mut self, token: Token) {
        let inline_literal = Inline::InlineLiteral(InlineLiteral::new_text_from_token(&token));
        if let Some(last_inline) = self.inline_stack.back_mut() {
            match last_inline {
                Inline::InlineSpan(span) => {
                    if self.in_inline_span {
                        span.add_inline(inline_literal);
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineLiteral(prior_literal) => {
                    if matches!(
                        prior_literal.name,
                        InlineLiteralName::Charref | InlineLiteralName::Raw
                    ) {
                        // character references and passthroughs stay on their own
                        self.inline_stack.push_back(inline_literal)
                    } else {
                        prior_literal.add_text_from_token(&token)
                    }
                }
                Inline::InlineRef(inline_ref) => {
                    if inline_ref.open {
                        inline_ref.add_text_from_token(token)
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineBreak(_) => {
                    // can't add to the back, so just add the literal
                    self.inline_stack.push_back(inline_literal)
                }
            }
        } else {
            self.inline_stack.push_back(inline_literal)
        }
    }

    fn pass_text_to_last_inline(&mut self, token: Token, raw: bool) {
        let inline_literal = Inline::InlineLiteral(if raw {
            InlineLiteral::new_raw_from_token(&token)
        } else {
            InlineLiteral::new_text_from_token_pass(&token)
        });
        if let Some(last_inline) = self.inline_stack.back_mut() {
            match last_inline {
                Inline::InlineSpan(span) => {
                    if self.in_inline_span {
                        span.add_inline(inline_literal);
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineLiteral(prior_literal) => {
                    let same_kind = match prior_literal.name {
                        InlineLiteralName::Raw => raw,
                        InlineLiteralName::Text => !raw,
                        InlineLiteralName::Charref => false,
                    };
                    if same_kind {
                        prior_literal.pass_text_from_token(&token)
                    } else {
                        // passthrough text must not be mixed into regular text, or vice versa
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineRef(inline_ref) => {
                    if inline_ref.open {
                        inline_ref.pass_text_from_token(token)
                    } else {
                        self.inline_stack.push_back(inline_literal)
                    }
                }
                Inline::InlineBreak(_) => {
                    // can't add to the back, so just add the literal
                    self.inline_stack.push_back(inline_literal)
                }
            }
        } else {
            self.inline_stack.push_back(inline_literal)
        }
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
