//! Conditional directives: whether what they hold is shown (see `scanner/conditionals.rs`)

use log::{info, warn};

use crate::errors::ParserError;
use crate::graph::asg::Asg;
use crate::graph::blocks::Block;
use crate::scanner::conditionals::{Conditional, DirectiveKind};
use crate::scanner::{Scanner, Token, TokenType};

use super::Parser;
use super::ifeval::Expression;
use super::includes::IncludedText;

/// How deeply conditionals can nest
const MAX_CONDITIONAL_DEPTH: usize = 64;

impl Parser {
    /// Parses what a conditional holds, if it's shown. In an included file, `included` says which
    /// of its lines are; a conditional whose directive isn't among them hides nothing
    pub(super) fn parse_conditional(
        &mut self,
        token: &Token,
        directive_included: bool,
        included: &mut IncludedText,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let Some(conditional) = Conditional::at_start(&token.lexeme) else {
            return Ok(());
        };
        if directive_included {
            warn_about(&conditional, token.line);
        }
        let mut shown = !directive_included || self.is_met(&conditional, token.line);
        if shown && self.conditional_depth >= MAX_CONDITIONAL_DEPTH {
            warn!(
                "Line {}: {} is nested too deeply; leaving out the text it holds",
                token.line, conditional.line
            );
            shown = false;
        }
        if !shown && !included.is_selective() {
            return Ok(());
        }
        let mut scanner = Scanner::new_with_stack(&conditional.body, self.file_stack.clone());
        scanner.start_at_line(token.line + conditional.body_offset);
        scanner.set_table_delimiter(self.open_table_delimiter());
        scanner.set_verbatim(self.open_verbatim_delimiter());
        if !shown {
            // the hidden lines can still say where the include's tags start and end
            return included.pass_over(scanner);
        }
        // the end of what the conditional holds isn't the end of a file
        let tokens = scanner
            .filter(|token| !matches!(token, Ok(token) if token.token_type() == TokenType::Eof));
        self.conditional_depth += 1;
        let result = self.parse_included_text(tokens, included, asg);
        self.conditional_depth -= 1;
        result
    }

    /// Whether the attributes a directive names are set (or not, for `ifndef`), or its comparison is
    /// true
    fn is_met(&self, conditional: &Conditional, line: usize) -> bool {
        let directive = &conditional.directive;
        // like Asciidoctor, attribute names have no case
        let is_set = |name: &str| self.document_attributes.is_set(&name.to_lowercase());
        let target = directive.target;
        let all_are_set = if target.contains(',') {
            target.split(',').any(is_set)
        } else {
            target.split('+').all(is_set)
        };
        match directive.kind {
            DirectiveKind::Ifdef => all_are_set,
            DirectiveKind::Ifndef => !all_are_set,
            DirectiveKind::Ifeval => {
                let Some(expression) = Expression::new(directive.text) else {
                    warn!(
                        "Line {line}: {} isn't a comparison; leaving out the text it holds",
                        conditional.line
                    );
                    return false;
                };
                expression.is_true(|text| self.fill_in_attributes_that_are_set(text))
            }
            DirectiveKind::Endif => false,
        }
    }

    /// The kind and length of the open verbatim block's delimiter, if there is one
    fn open_verbatim_delimiter(&self) -> Option<(TokenType, usize)> {
        let mode = self.open_parse_after_as_text_type.filter(|mode| {
            matches!(
                mode,
                TokenType::SourceBlock | TokenType::LiteralBlock | TokenType::PassthroughBlock
            )
        })?;
        let Some(Block::LeafBlock(leaf)) = self.block_stack.last() else {
            return None;
        };
        let Some(delimiter) = &leaf.delimiter else {
            // a paragraph (see `Scanner::verbatim`)
            return self.in_text_paragraph.then_some((mode, 0));
        };
        // (its style can make a block another kind than its delimiter does)
        let kind = match delimiter.as_bytes() {
            b"--" => TokenType::OpenBlock,
            [mark, ..] => TokenType::block_from_char(char::from(*mark)).ok()?,
            [] => return None,
        };
        Some((kind, delimiter.len()))
    }
}

/// Reports an `endif::[]` with no conditional to end
pub(super) fn warn_stray_endif(line: usize, directive: &str) {
    warn!("Line {line}: {directive} doesn't end a conditional; ignoring it");
}

/// Reports what is wrong with a conditional
fn warn_about(conditional: &Conditional, line: usize) {
    let directive = conditional.line;
    if !conditional.directive.is_valid() {
        warn!("Line {line}: {directive} isn't a valid directive; ignoring it");
    } else if conditional.directive.kind == DirectiveKind::Endif {
        warn_stray_endif(line, directive);
    } else if conditional.directive.kind == DirectiveKind::Ifeval
        && !conditional.directive.target.is_empty()
    {
        // (the specification keeps it for something it may mean later)
        info!("Line {line}: ifeval has no use for what is before its brackets; ignoring it");
    }
    if !conditional.is_closed {
        warn!("Line {line}: {directive} is never closed; it runs to the end of the file");
    }
}
