//! Conditional directives: whether what they hold is shown (see `scanner/conditionals.rs`)

use log::warn;

use crate::errors::ParserError;
use crate::graph::asg::Asg;
use crate::graph::blocks::{Block, LeafBlock};
use crate::scanner::conditionals::{Conditional, Directive, DirectiveKind};
use crate::scanner::{Scanner, Token, TokenType};

use super::Parser;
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
        let mut shown = !directive_included || self.is_met(&conditional.directive);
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

    /// Whether the attributes a directive names are set (or not, for `ifndef`)
    fn is_met(&self, directive: &Directive) -> bool {
        // like Asciidoctor, attribute names have no case
        let is_set = |name: &str| {
            self.document_attributes
                .keys()
                .any(|key| key.eq_ignore_ascii_case(name))
        };
        let target = directive.target;
        let all_are_set = if target.contains(',') {
            target.split(',').any(is_set)
        } else {
            target.split('+').all(is_set)
        };
        match directive.kind {
            DirectiveKind::Ifdef => all_are_set,
            DirectiveKind::Ifndef => !all_are_set,
            DirectiveKind::Ifeval => true,
            DirectiveKind::Endif => false,
        }
    }

    /// The kind and length of the open verbatim block's delimiter, if there is one
    fn open_verbatim_delimiter(&self) -> Option<(TokenType, usize)> {
        match (self.open_parse_after_as_text_type, self.block_stack.last()) {
            (
                Some(
                    kind @ (TokenType::SourceBlock
                    | TokenType::LiteralBlock
                    | TokenType::PassthroughBlock),
                ),
                Some(Block::LeafBlock(LeafBlock {
                    delimiter: Some(delimiter),
                    ..
                })),
            ) => Some((kind, delimiter.len())),
            _ => None,
        }
    }
}

/// Reports what is wrong with a conditional
fn warn_about(conditional: &Conditional, line: usize) {
    let directive = conditional.line;
    if !conditional.directive.is_valid() {
        warn!("Line {line}: {directive} isn't a valid directive; ignoring it");
    } else if conditional.directive.kind == DirectiveKind::Endif {
        warn!("Line {line}: {directive} doesn't end a conditional; ignoring it");
    } else if conditional.directive.kind == DirectiveKind::Ifeval {
        warn!("Line {line}: ifeval isn't supported; keeping the text it holds");
    }
    if !conditional.is_closed {
        warn!("Line {line}: {directive} is never closed; it runs to the end of the file");
    }
}
