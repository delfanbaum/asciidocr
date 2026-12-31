use super::page::{ADMONITION_INDENT, EPIGRAPH_GAP, EPIGRAPH_INDENT, EPIGRAPH_SPACE, TEXT_WIDTH};
use docx_rs::{
    AlignmentType, LineSpacing, RunFonts, SpecialIndentType, Style, StyleType, Tab, TabLeaderType,
    TabValueType, VertAlignType,
};

/// A font for all the text but East Asian scripts, which keep the word processor's choice
pub fn font(name: &str) -> RunFonts {
    RunFonts::new().ascii(name).hi_ansi(name).cs(name)
}

#[derive(Debug, Clone)]
pub enum DocumentStyles {
    Normal,
    NoSpacing,
    Monospace,
    Title,
    Heading(usize),
    BlockTitle,
    AdmonitionText,
    ExampleText,
    SidebarTitle,
    SidebarText,
    Quote,
    Verse,
    Epigraph,
    EpigraphVerse,
    EpigraphAttribution,
    ListParagraph,
    ListParagraphContinue,
    OrderedListParagraph(usize),
    DefinitionTerm,
    Definition,
    ThematicBreak,
    Table,
    TableHeader,
    Figure,
    Caption,
    ContentsTitle,
    /// an entry in the table of contents, at a level counting from 1
    Contents(usize),
}

impl DocumentStyles {
    pub fn style_id(&self) -> String {
        match self {
            DocumentStyles::Normal => "Normal".into(),
            DocumentStyles::NoSpacing => "No Spacing".into(),
            DocumentStyles::Monospace => "Monospace".into(),
            DocumentStyles::Title => "Title".into(),
            DocumentStyles::Heading(level) => format!("Heading {}", level),
            DocumentStyles::BlockTitle => "Block Title".into(),
            DocumentStyles::AdmonitionText => "Admonition Text".into(),
            DocumentStyles::ExampleText => "Example Text".into(),
            DocumentStyles::SidebarTitle => "Sidebar Title".into(),
            DocumentStyles::SidebarText => "Sidebar Text".into(),
            DocumentStyles::Quote => "Quote".into(),
            DocumentStyles::Verse => "Verse".into(),
            DocumentStyles::Epigraph => "Epigraph".into(),
            DocumentStyles::EpigraphVerse => "Epigraph Verse".into(),
            DocumentStyles::EpigraphAttribution => "Epigraph Attribution".into(),
            DocumentStyles::ListParagraph => "ListParagraph".into(),
            DocumentStyles::ListParagraphContinue => "ListParagraphContinue".into(),
            DocumentStyles::OrderedListParagraph(id) => format!("NumberedListParagraph_{}", id),
            DocumentStyles::DefinitionTerm => "Definition Term".into(),
            DocumentStyles::Definition => "Definition".into(),
            DocumentStyles::ThematicBreak => "Thematic Break".into(),
            DocumentStyles::Table => "Table".into(),
            DocumentStyles::TableHeader => "Table Header".into(),
            DocumentStyles::Figure => "Figure".into(),
            DocumentStyles::Caption => "Caption".into(),
            DocumentStyles::ContentsTitle => "TOCHeading".into(),
            DocumentStyles::Contents(level) => format!("TOC{level}"),
        }
    }

    pub fn generate(&self) -> Style {
        match self {
            // built with the builder rather than struct literals, because docx-rs adds fields to
            // `Style` in patch releases (0.4.22 did), which breaks struct literals
            DocumentStyles::Normal => Style::new("Normal", StyleType::Paragraph)
                .name("Normal")
                .size(24)
                .fonts(font("Times New Roman"))
                .line_spacing(LineSpacing::new().line(480))
                .indent(None, Some(SpecialIndentType::FirstLine(720)), None, None),
            DocumentStyles::NoSpacing => Style::new("No Spacing", StyleType::Paragraph)
                .name("No Spacing")
                .size(24)
                .fonts(font("Times New Roman"))
                .line_spacing(LineSpacing::new().line(240))
                .indent(None, Some(SpecialIndentType::FirstLine(720)), None, None),
            DocumentStyles::Monospace => Style::new("Monospace", StyleType::Paragraph)
                .name("Monospace")
                .size(20)
                .fonts(font("Courier New"))
                .line_spacing(LineSpacing::new().line(240).after(240))
                .indent(Some(720), Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::Title => Style::new("Title", StyleType::Paragraph)
                .name("Title")
                .based_on("Normal")
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
                .bold(),
            DocumentStyles::Heading(level) => {
                let heading_style_name = format!("Heading {}", level);
                // (Word knows its own headings by their lowercase names)
                Style::new(&heading_style_name, StyleType::Paragraph)
                    .name(heading_style_name.to_lowercase())
                    // (outline levels count from 0, and Word has nine)
                    .outline_lvl(level.saturating_sub(1).min(8))
                    .based_on("Normal")
                    .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
                    .bold()
            }
            DocumentStyles::BlockTitle => Style::new("Block Title", StyleType::Paragraph)
                .name("Block Title")
                .based_on("Normal")
                .italic()
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::AdmonitionText => Style::new("Admonition Text", StyleType::Paragraph)
                .name("Admonition Text")
                .based_on("Normal")
                .line_spacing(LineSpacing::new().line(240).after(240))
                .indent(
                    Some(ADMONITION_INDENT),
                    Some(SpecialIndentType::FirstLine(0)),
                    Some(ADMONITION_INDENT),
                    None,
                ),
            DocumentStyles::ExampleText => Style::new("Example Text", StyleType::Paragraph)
                .name("Example Text")
                .based_on("Normal")
                .indent(Some(720), Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::SidebarTitle => Style::new("Sidebar Title", StyleType::Paragraph)
                .name("Sidebar Title")
                .based_on("Normal")
                .bold()
                .align(AlignmentType::Center)
                .line_spacing(LineSpacing::new().line(240).after(240))
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            // the box sets it apart; its text is like the body's
            DocumentStyles::SidebarText => Style::new("Sidebar Text", StyleType::Paragraph)
                .name("Sidebar Text")
                .based_on("Normal"),
            DocumentStyles::Quote => Style::new("Quote", StyleType::Paragraph)
                .name("Quote")
                .based_on("Normal")
                .next("Normal")
                .indent(Some(720), Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::Verse => Style::new("Verse", StyleType::Paragraph)
                .name("Verse")
                .based_on("No Spacing")
                .next("Normal")
                // no left margin: the first line starts at it, and wrapped lines hang in
                .indent(
                    Some(720),
                    Some(SpecialIndentType::Hanging(720)),
                    Some(0),
                    None,
                ),
            DocumentStyles::Epigraph => Style::new("Epigraph", StyleType::Paragraph)
                .name("Epigraph")
                .based_on("Normal")
                .next("Normal")
                .italic()
                .line_spacing(LineSpacing::new().line(240).after(EPIGRAPH_GAP))
                .indent(
                    Some(EPIGRAPH_INDENT),
                    Some(SpecialIndentType::FirstLine(0)),
                    Some(EPIGRAPH_INDENT),
                    None,
                ),
            // based on the epigraph's, so that changing that changes this too
            DocumentStyles::EpigraphVerse => Style::new("Epigraph Verse", StyleType::Paragraph)
                .name("Epigraph Verse")
                .based_on("Epigraph")
                .next("Normal")
                .line_spacing(LineSpacing::new().line(240).after(0))
                // wrapped lines hang in
                .indent(
                    Some(EPIGRAPH_INDENT + 720),
                    Some(SpecialIndentType::Hanging(720)),
                    Some(EPIGRAPH_INDENT),
                    None,
                ),
            DocumentStyles::EpigraphAttribution => {
                Style::new("Epigraph Attribution", StyleType::Paragraph)
                    .name("Epigraph Attribution")
                    .based_on("Normal")
                    .next("Normal")
                    .align(AlignmentType::Right)
                    .line_spacing(LineSpacing::new().line(240).after(EPIGRAPH_SPACE))
                    .indent(
                        Some(EPIGRAPH_INDENT),
                        Some(SpecialIndentType::FirstLine(0)),
                        Some(EPIGRAPH_INDENT),
                        None,
                    )
            }
            DocumentStyles::ListParagraph => Style::new("ListParagraph", StyleType::Paragraph)
                .name("ListParagraph")
                .based_on("No Spacing")
                .line_spacing(LineSpacing::new().line(480))
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::ListParagraphContinue => {
                Style::new("ListParagraphContinue", StyleType::Paragraph)
                    .name("ListParagraphContinue")
                    .based_on("No Spacing")
                    .line_spacing(LineSpacing::new().line(480))
                    .indent(Some(720), Some(SpecialIndentType::FirstLine(0)), None, None)
            }
            DocumentStyles::OrderedListParagraph(id) => {
                let id = format!("NumberedListParagraph_{}", id);
                Style::new(&id, StyleType::Paragraph)
                    .name(id)
                    .based_on("Normal")
                    .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
            }
            DocumentStyles::DefinitionTerm => Style::new("Definition Term", StyleType::Paragraph)
                .name("Definition Term")
                .based_on("Normal")
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
                .bold(),
            DocumentStyles::Definition => Style::new("Definition", StyleType::Paragraph)
                .name("Definition")
                .based_on("Normal")
                .indent(Some(720), Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::ThematicBreak => Style::new("Thematic Break", StyleType::Paragraph)
                .name("Thematic Break")
                .based_on("Normal")
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
                .align(AlignmentType::Center),
            DocumentStyles::Table => Style::new("Table", StyleType::Paragraph)
                .name("Table")
                .based_on("Normal")
                .line_spacing(LineSpacing::new().line(240))
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::TableHeader => Style::new("Table Header", StyleType::Paragraph)
                .name("Table Header")
                .based_on("Table")
                .bold(),
            // an image's paragraph, which double spacing would pad out
            DocumentStyles::Figure => Style::new("Figure", StyleType::Paragraph)
                .name("Figure")
                .based_on("Normal")
                .line_spacing(LineSpacing::new().line(240).after(0))
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::Caption => Style::new("Caption", StyleType::Paragraph)
                .name("caption")
                .based_on("Normal")
                .italic()
                .line_spacing(LineSpacing::new().line(240).after(240))
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            // (Word knows the styles of a table of contents by these names. The title looks like
            // a heading, but isn't one, or the table would list itself)
            DocumentStyles::ContentsTitle => Style::new(self.style_id(), StyleType::Paragraph)
                .name("TOC Heading")
                .based_on("Normal")
                .next("Normal")
                .bold()
                .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None),
            DocumentStyles::Contents(level) => {
                let mut style = Style::new(self.style_id(), StyleType::Paragraph)
                    .name(format!("toc {level}"))
                    .based_on("Normal")
                    .next("Normal")
                    .indent(
                        Some(360 * (*level as i32 - 1)),
                        Some(SpecialIndentType::FirstLine(0)),
                        None,
                        None,
                    );
                // where Word puts the page numbers
                style.paragraph_property = style.paragraph_property.add_tab(
                    Tab::new()
                        .val(TabValueType::Right)
                        .leader(TabLeaderType::Dot)
                        .pos(TEXT_WIDTH),
                );
                style
            }
        }
    }

    /// The text of a footnote
    pub fn footnote_text() -> Style {
        Style::new("FootnoteText", StyleType::Paragraph)
            .name("footnote text")
            .based_on("Normal")
            .size(20)
            .line_spacing(LineSpacing::new().line(240).after(0))
            .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
    }

    /// A footnote's number, in the text and in the note
    pub fn footnote_reference() -> Style {
        let mut style =
            Style::new("FootnoteReference", StyleType::Character).name("footnote reference");
        style.run_property = style.run_property.vert_align(VertAlignType::SuperScript);
        style
    }

    /// The text of a link to an address
    pub fn hyperlink() -> Style {
        Style::new("Hyperlink", StyleType::Character)
            .name("Hyperlink")
            .color("0563C1")
            .underline("single")
    }

    /// A line of the contact details on a title page
    pub fn contact() -> Style {
        Style::new("Contact", StyleType::Paragraph)
            .name("Contact")
            .based_on("Normal")
            .line_spacing(LineSpacing::new().line(240))
            .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
    }

    /// The authors, under the title on a title page
    pub fn byline() -> Style {
        Style::new("Byline", StyleType::Paragraph)
            .name("Byline")
            .based_on("Normal")
            .indent(None, Some(SpecialIndentType::FirstLine(0)), None, None)
            .align(AlignmentType::Center)
    }

    // convenience functions for common styles
    pub fn normal() -> Style {
        Self::Normal.generate()
    }
    pub fn no_spacing() -> Style {
        Self::NoSpacing.generate()
    }
    pub fn title() -> Style {
        Self::Title.generate()
    }
}
