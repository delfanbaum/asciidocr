//! The title page that can go ahead of a manuscript: contact details at the top left, the word
//! count at the top right, and the title and byline about a third of the way down

use crate::graph::substitutions::decode_references;
use docx_rs::{
    AlignmentType, LineSpacing, PageSize, Paragraph, Run, SectionProperty, Tab, TabValueType,
};

use crate::graph::{asg::Asg, header::Header};

use super::page::{PAGE_HEIGHT, PAGE_WIDTH, TEXT_WIDTH, page_margins};
use super::writer::DocxWriter;

/// The attributes that add lines of contact details, in the order the lines are written
const CONTACT_ATTRIBUTES: [&str; 4] = ["address", "address2", "address3", "phone"];

/// Where the title starts, below the top margin: about a third of the way down the page
const TITLE_DEPTH: u32 = 3840;

/// The height of a single-spaced line of 12pt text, about
const LINE_HEIGHT: u32 = 276;

/// The paragraphs of the title page. The last one ends a section of its own, which has no
/// running header; the pages after it are to be numbered from 1.
pub(super) fn title_page(
    writer: &mut DocxWriter,
    graph: &Asg,
    header: &Header,
    round_word_count: bool,
) -> Vec<Paragraph> {
    let names: Vec<&str> = header
        .authors
        .iter()
        .flatten()
        .map(|author| author.fullname.as_str())
        .filter(|name| !name.is_empty())
        .collect();
    let email = header
        .authors
        .iter()
        .flatten()
        .next()
        .map(|author| author.address.as_str());
    let attribute = |name: &str| graph.attributes.as_ref()?.get(name).map(String::as_str);
    // the first author is the one to write to
    let mut contact: Vec<&str> = names.first().copied().into_iter().collect();
    contact.extend(CONTACT_ATTRIBUTES.into_iter().filter_map(attribute));
    contact.extend(email);
    contact.retain(|line| !line.is_empty());
    if names.is_empty() {
        // the word count's line, with nothing on its left
        contact.insert(0, "");
    }

    let mut page = vec![];
    for (i, line) in contact.iter().enumerate() {
        let mut run = Run::new().add_text(decode_references(line));
        let mut para = Paragraph::new().style("Contact");
        if i == 0 {
            para = para.add_tab(Tab::new().val(TabValueType::Right).pos(TEXT_WIDTH));
            run = run
                .add_tab()
                .add_text(word_count(graph.word_count(), round_word_count));
        }
        page.push(para.add_run(run));
    }

    let above = TITLE_DEPTH
        .saturating_sub(LINE_HEIGHT * contact.len() as u32)
        .max(720);
    let title = Paragraph::new()
        .style("Title")
        .align(AlignmentType::Center)
        .line_spacing(LineSpacing::new().line(480).before(above));
    page.push(writer.add_inlines_to_para(title, &header.title));
    if let Some(byline) = byline(&names) {
        page.push(
            Paragraph::new()
                .style("Byline")
                .add_run(Run::new().add_text(decode_references(&byline))),
        );
    }
    // (docx-rs doesn't find the links in its own sections, so this one is made by hand)
    let section = SectionProperty::new()
        .page_size(PageSize::new().size(PAGE_WIDTH, PAGE_HEIGHT))
        .page_margin(page_margins());
    if let Some(last) = page.pop() {
        page.push(last.section_property(section));
    }
    page
}

/// "by Ann Lee, Bo Day and Cy Fox"
fn byline(names: &[&str]) -> Option<String> {
    let (last, others) = names.split_last()?;
    Some(match others {
        [] => format!("by {last}"),
        _ => format!("by {} and {last}", others.join(", ")),
    })
}

/// "3,187 words", or rounded to the nearest hundred, "about 3,200 words". A count too small to
/// round stays as it is.
fn word_count(count: usize, round: bool) -> String {
    let rounded = (count + 50) / 100 * 100;
    let (about, count) = match round && rounded > 0 {
        true => ("about ", rounded),
        false => ("", count),
    };
    let digits = count.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let words = if count == 1 { "word" } else { "words" };
    format!("{about}{grouped} {words}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::none(0, false, "0 words")]
    #[case::hundreds(999, false, "999 words")]
    #[case::thousands(1000, false, "1,000 words")]
    #[case::half_up(150, true, "about 200 words")]
    #[case::below_half(49, true, "49 words")]
    fn word_counts(#[case] count: usize, #[case] round: bool, #[case] expected: &str) {
        assert_eq!(word_count(count, round), expected);
    }
}
