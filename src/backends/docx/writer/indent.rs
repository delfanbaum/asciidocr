//! Moves paragraphs that have been written further in

use docx_rs::{Indent, Paragraph, SpecialIndentType, Styles};

use crate::backends::docx::numbering::{MARKER_HANG, level_indent};
use crate::backends::docx::page::ADMONITION_INDENT;
use crate::backends::docx::styles::DocumentStyles;

/// Starts a paragraph's lines, the first included, this far in
pub(super) fn indented(para: Paragraph, left: i32) -> Paragraph {
    para.indent(
        Some(left),
        Some(SpecialIndentType::FirstLine(0)),
        None,
        None,
    )
}

/// Indents a paragraph inside an admonition by the admonition's indent, on both sides
pub(super) fn indent_with_admonition(para: &mut Paragraph, styles: &Styles) {
    // the admonition's own paragraphs have it from their style
    let admonition_style = DocumentStyles::AdmonitionText.style_id();
    if para.property.indent.is_none()
        && para
            .property
            .style
            .as_ref()
            .is_some_and(|style| style.val == admonition_style)
    {
        return;
    }
    shift_paragraph(para, styles, ADMONITION_INDENT, Some(ADMONITION_INDENT));
}

/// Moves a paragraph to the right of where it is (by its own indent, its list level's or its
/// style's), and sets its right indent if one is given
pub(super) fn shift_paragraph(para: &mut Paragraph, styles: &Styles, by: i32, right: Option<i32>) {
    let style = para
        .property
        .style
        .as_ref()
        .and_then(|style| styles.find_style_by_id(&style.val));
    let level = para
        .property
        .numbering_property
        .as_ref()
        .and_then(|numbering| numbering.level.as_ref());
    let (left, special, end) = match (&para.property.indent, level) {
        (Some(own), _) => (own.start, own.special_indent, own.end),
        // (a paragraph's indent replaces its list level's, so that is repeated here)
        (None, Some(level)) => (
            Some(level_indent(level.val)),
            Some(SpecialIndentType::Hanging(MARKER_HANG)),
            None,
        ),
        (None, None) => match style {
            Some(style) => style
                .paragraph_property
                .indent
                .as_ref()
                .map_or((None, None, None), |indent| {
                    (indent.start, indent.special_indent, indent.end)
                }),
            // (an image, say, which shouldn't take the body's first-line indent here)
            None => (None, Some(SpecialIndentType::FirstLine(0)), None),
        },
    };
    para.property.indent = Some(Indent::new(
        Some(left.unwrap_or(0) + by),
        special,
        right.or(end),
        None,
    ));
}
