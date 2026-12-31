//! Epigraphs: quotes and poems with the `[epigraph]` style or role, and a book's pages of them,
//! which are sections with that style

use docx_rs::{DocumentChild, Docx, LineSpacing, Paragraph, Run};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{LeafBlock, ParentBlock, Section},
    metadata::ElementMetadata,
    substitutions::decode_references,
};

use super::super::page::{EPIGRAPH_GAP, EPIGRAPH_SPACE};
use super::super::styles::DocumentStyles;
use super::*;

const EPIGRAPH: &str = "epigraph";

impl DocxWriter {
    /// Whether a quote or a poem is an epigraph: it says so, or it is on a page of them
    pub(super) fn is_epigraph(&self, metadata: Option<&ElementMetadata>) -> bool {
        self.context.in_epigraphs
            || metadata.is_some_and(|metadata| {
                metadata.roles.iter().any(|role| role == EPIGRAPH)
                    || metadata
                        .attributes
                        .get("positional_1")
                        .is_some_and(|style| style == EPIGRAPH)
            })
    }

    /// Whether a section is a page of a book's epigraphs, which has no heading
    pub(super) fn is_epigraph_page(&self, section: &Section) -> bool {
        self.layout.is_book() && section.style() == Some(EPIGRAPH)
    }

    pub(super) fn add_epigraph(
        &mut self,
        docx: &mut Docx,
        parent: &ParentBlock,
    ) -> Result<(), DocxRenderError> {
        self.add_title(docx, &parent.title, None)?;
        let start = docx.document.children.len();
        self.with_context(
            |context| context.in_epigraphs = true,
            |writer| {
                writer.in_style(docx, DocumentStyles::Epigraph, |writer, docx| {
                    writer.write_blocks(docx, &parent.blocks)
                })
            },
        )?;
        self.end_epigraph(docx, start, parent.metadata.as_ref())
    }

    /// A poem as an epigraph: its lines, with who wrote it below rather than above
    pub(super) fn add_verse_epigraph(
        &mut self,
        docx: &mut Docx,
        block: &LeafBlock,
    ) -> Result<(), DocxRenderError> {
        self.add_title(docx, &block.title, None)?;
        // the style of a poem's lines is based on this one
        self.add_style(docx, DocumentStyles::Epigraph.generate());
        let start = docx.document.children.len();
        self.in_style(docx, DocumentStyles::EpigraphVerse, |writer, docx| {
            writer.add_verse_lines(docx, block);
            Ok(())
        })?;
        self.end_epigraph(docx, start, block.metadata.as_ref())
    }

    /// Writes who an epigraph is by and where it's from, if it says, and leaves space below it.
    /// Its text is what was written since `start`
    fn end_epigraph(
        &mut self,
        docx: &mut Docx,
        start: usize,
        metadata: Option<&ElementMetadata>,
    ) -> Result<(), DocxRenderError> {
        let credit = |name: &str| {
            metadata?
                .attributes
                .get(name)
                .filter(|credit| !credit.is_empty())
                .map(|credit| decode_references(credit))
        };
        let author = credit("attribution");
        let source = credit("citation");
        let has_credits = author.is_some() || source.is_some();

        let written = docx.document.children.len() > start;
        if written && let Some(DocumentChild::Paragraph(last)) = docx.document.children.last_mut() {
            let text = std::mem::take(&mut **last);
            // (a poem's lines have no space between them, so the last needs it given)
            let (text, space) = if has_credits {
                (text.keep_next(true), EPIGRAPH_GAP)
            } else {
                (text, EPIGRAPH_SPACE)
            };
            **last = text.line_spacing(LineSpacing::new().after(space));
        }
        if !has_credits {
            return Ok(());
        }

        let separator = if author.is_some() && source.is_some() {
            ", "
        } else {
            ""
        };
        let by = format!("— {}{separator}", author.unwrap_or_default());
        let mut para = Paragraph::new().add_run(Run::new().add_text(by));
        if let Some(source) = source {
            para = para.add_run(Run::new().add_text(source).italic());
        }
        self.in_style(docx, DocumentStyles::EpigraphAttribution, |writer, docx| {
            writer.add_paragraph(docx, para);
            Ok(())
        })
    }
}
