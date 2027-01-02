//! Lists and description lists, and their items

use crate::graph::{NodeTypes, blocks::Block, inlines::Inline, location::Location};
use crate::scanner::Token;
use serde::Serialize;

use super::metadata::ElementMetadata;

/// An ordered or unordered list
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct List {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    marker: String,
    /// Whether the items are numbered
    pub variant: ListVariant,
    /// The items ([`Block::ListItem`]s)
    pub items: Vec<Block>,
    /// The block title above the list, if any
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<Inline>,
    /// The list's attributes, roles and options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// Where the list starts and ends in the source
    pub location: Vec<Location>,
}

impl PartialEq for List {
    fn eq(&self, other: &Self) -> bool {
        self.variant == other.variant
    }
}

impl List {
    /// Creates an empty list; the marker is the first item's marker as written (`*`, `**`, `-`,
    /// `.`, `1.`, ...), without whitespace
    pub(crate) fn new(variant: ListVariant, marker: String, location: Vec<Location>) -> Self {
        List {
            name: "list".to_string(),
            node_type: NodeTypes::Block,
            marker: marker.trim().to_string(),
            variant,
            items: vec![],
            title: vec![],
            metadata: None,
            location,
        }
    }

    pub(crate) fn add_item(&mut self, item: Block) {
        self.items.push(item)
    }

    /// Gives the list and its items this marker (see [`build`](super::build))
    pub(super) fn set_marker(&mut self, marker: String) {
        for item in &mut self.items {
            if let Block::ListItem(item) = item {
                item.marker = marker.clone();
            }
        }
        self.marker = marker;
    }

    /// The marker of the list's first item, as written (`*`, `..`, `1.`, ...)
    pub fn marker(&self) -> &str {
        &self.marker
    }

    /// How the list is numbered, if it is an ordered list: as its style says (`[loweralpha]`), or
    /// else as its marker does
    pub fn numeral_style(&self) -> Option<NumeralStyle> {
        (self.variant == ListVariant::Ordered).then(|| {
            self.metadata
                .as_ref()
                .and_then(ElementMetadata::style)
                .and_then(NumeralStyle::from_name)
                .unwrap_or_else(|| NumeralStyle::from_marker(&self.marker))
        })
    }

    /// The number the list says it starts at (`[start=4]`), if it does
    pub fn start(&self) -> Option<i32> {
        parse_start(self.metadata.as_ref()?.attributes.get("start")?)
    }

    /// Whether the numbers count down (`[%reversed]`)
    pub fn is_reversed(&self) -> bool {
        self.metadata
            .as_ref()
            .is_some_and(|metadata| metadata.has_option("reversed"))
    }

    /// Whether any of the items has a checkbox (`* [x] done`)
    pub fn is_checklist(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item, Block::ListItem(item) if item.checked().is_some()))
    }

    /// The number of the item at this index. Like HTML's, a reversed list without a start counts
    /// down to 1
    #[cfg_attr(not(any(feature = "docx", feature = "term")), allow(dead_code))]
    pub(crate) fn item_number(&self, index: usize) -> i64 {
        let index = i64::try_from(index).unwrap_or(i64::MAX);
        let start = self.start().map(i64::from);
        if self.is_reversed() {
            let count = i64::try_from(self.items.len()).unwrap_or(i64::MAX);
            start.unwrap_or(count).saturating_sub(index)
        } else {
            start.unwrap_or(1).saturating_add(index)
        }
    }
}

/// The value of a list's `start` attribute, if it's a number
pub(crate) fn parse_start(value: &str) -> Option<i32> {
    value.trim().parse().ok()
}

/// How an ordered list is numbered. A style above the list says (`[loweralpha]`); without one, like
/// Asciidoctor, it follows the marker, not the list's depth: `.` and `1.` are arabic, `..` and `a.` lower alpha, `...` and `i)` lower roman,
/// `....` and `A.` upper alpha, `.....` and `I)` upper roman.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NumeralStyle {
    /// 1, 2, 3
    Arabic,
    /// a, b, c
    LowerAlpha,
    /// i, ii, iii
    LowerRoman,
    /// A, B, C
    UpperAlpha,
    /// I, II, III
    UpperRoman,
    /// α, β, γ (no marker asks for it, only `[lowergreek]`)
    LowerGreek,
}

impl NumeralStyle {
    /// The style for a list whose items have this marker
    pub fn from_marker(marker: &str) -> Self {
        match marker {
            ".." => Self::LowerAlpha,
            "..." => Self::LowerRoman,
            "...." => Self::UpperAlpha,
            "....." => Self::UpperRoman,
            _ if marker.len() == 2
                && marker.ends_with('.')
                && marker.starts_with(|c: char| c.is_ascii_alphabetic()) =>
            {
                if marker.starts_with(|c: char| c.is_ascii_lowercase()) {
                    Self::LowerAlpha
                } else {
                    Self::UpperAlpha
                }
            }
            _ if marker.ends_with(')') => {
                if marker.starts_with(['i', 'v', 'x']) {
                    Self::LowerRoman
                } else {
                    Self::UpperRoman
                }
            }
            _ => Self::Arabic,
        }
    }

    /// The style with this name, as in an attribute line (`[loweralpha]`)
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "arabic" | "decimal" => Some(Self::Arabic),
            "loweralpha" => Some(Self::LowerAlpha),
            "lowerroman" => Some(Self::LowerRoman),
            "upperalpha" => Some(Self::UpperAlpha),
            "upperroman" => Some(Self::UpperRoman),
            "lowergreek" => Some(Self::LowerGreek),
            _ => None,
        }
    }

    /// The `type` that an HTML `<ol>` in this style has. Arabic is the default, and HTML has
    /// none for Greek letters
    pub(crate) fn html_type(&self) -> Option<&'static str> {
        match self {
            Self::Arabic | Self::LowerGreek => None,
            Self::LowerAlpha => Some("a"),
            Self::LowerRoman => Some("i"),
            Self::UpperAlpha => Some("A"),
            Self::UpperRoman => Some("I"),
        }
    }

    /// The name Asciidoctor (and its stylesheet) uses: `arabic`, `loweralpha`, ...
    pub fn name(&self) -> &'static str {
        match self {
            Self::Arabic => "arabic",
            Self::LowerAlpha => "loweralpha",
            Self::LowerRoman => "lowerroman",
            Self::UpperAlpha => "upperalpha",
            Self::UpperRoman => "upperroman",
            Self::LowerGreek => "lowergreek",
        }
    }
}

/// The kinds of list
#[derive(Serialize, PartialEq, Eq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ListVariant {
    /// What the callouts in the code before it are (`<1>`)
    Callout,
    /// Numbered or lettered items
    Ordered,
    /// Bulleted items
    Unordered,
}

/// An item of an ordered or unordered list
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct ListItem {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    /// The item's marker, as written (`*`, `..`, `1.`)
    pub marker: String, // the lexeme with no space
    /// The item's own text
    pub principal: Vec<Inline>, // apparently this can also be optional!
    /// The blocks attached to the item, nested lists included
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>, // a LI can have subsequent blocks, too
    /// The item's attributes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// Where the item starts and ends in the source
    pub location: Vec<Location>,
}

impl PartialEq for ListItem {
    fn eq(&self, other: &Self) -> bool {
        self.marker == other.marker
    }
}

impl ListItem {
    pub(crate) fn new(marker: String, location: Vec<Location>) -> Self {
        let trimmed_mark = marker.trim().to_string();
        ListItem {
            name: "listItem".to_string(),
            node_type: NodeTypes::Block,
            marker: trimmed_mark,
            principal: vec![],
            blocks: vec![],
            metadata: None,
            location,
        }
    }

    pub(crate) fn add_inline(&mut self, inline: Inline) {
        self.principal.push(inline)
    }

    /// Gives the item a checkbox. Like Asciidoctor, it's kept as attributes: `checkbox`, and
    /// `checked` if it is
    pub(crate) fn add_checkbox(&mut self, checked: bool, token: &Token) {
        let metadata = ElementMetadata {
            line: token.line,
            location: token.locations(),
            ..Default::default()
        };
        self.set_checkbox(checked, metadata);
    }

    /// Gives the item a checkbox, and this metadata with it
    pub(super) fn set_checkbox(&mut self, checked: bool, mut metadata: ElementMetadata) {
        let mut set = |name: &str| metadata.attributes.insert(name.to_string(), String::new());
        set("checkbox");
        if checked {
            set("checked");
        }
        self.metadata = Some(metadata);
    }

    /// Whether the item's checkbox is checked, if it has one (`* [x] done`, `* [ ] to do`)
    pub fn checked(&self) -> Option<bool> {
        let attributes = &self.metadata.as_ref()?.attributes;
        attributes
            .contains_key("checkbox")
            .then(|| attributes.contains_key("checked"))
    }

    /// The item's own text
    pub fn principal(&self) -> Vec<Inline> {
        self.principal.clone()
    }

    /// The blocks attached to the item
    pub fn blocks(&self) -> Vec<Block> {
        self.blocks.clone()
    }
}

/// Functions essentially the same as a list
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct DList {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    marker: String,
    /// The items ([`Block::DListItem`]s)
    pub items: Vec<Block>,
    /// The block title above the list, if any
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<Inline>,
    /// The list's attributes, roles and options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// Where the list starts and ends in the source
    pub location: Vec<Location>,
}

impl PartialEq for DList {
    // all dlists are dlists
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl DList {
    /// The marker of the list's items, as written (e.g., `::`)
    pub fn marker(&self) -> &str {
        &self.marker
    }

    /// Creates an empty description list; the marker is its first item's (`::`, `;;`, ...)
    pub(crate) fn new(marker: String, location: Vec<Location>) -> Self {
        DList {
            name: "dlist".to_string(),
            node_type: NodeTypes::Block,
            marker: marker.trim().to_string(),
            items: vec![],
            title: vec![],
            metadata: None,
            location,
        }
    }
    pub(crate) fn add_item(&mut self, item: Block) {
        self.items.push(item)
    }
}

/// An item of a description list: one or more terms and their description
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct DListItem {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    marker: String, // the lexeme with no space
    /// each term is its own list of inlines, as in the ASG schema: a description can have
    /// several terms (`A::` directly followed by `B:: description`)
    pub terms: Vec<Vec<Inline>>,
    /// The description's text
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub principal: Vec<Inline>, // apparently this can also be optional!
    /// The blocks attached to the item
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>, // a LI can have subsequent blocks, too
    /// The item's attributes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// Where the item starts and ends in the source
    pub location: Vec<Location>,
}

impl PartialEq for DListItem {
    // all dlistitems are dlist items
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl DListItem {
    /// The item's marker, as written (e.g., `::`)
    pub fn marker(&self) -> &str {
        &self.marker
    }

    pub(crate) fn new_from_token(token: Token) -> Self {
        DListItem {
            name: "dlistItem".to_string(),
            node_type: NodeTypes::Block,
            marker: token.lexeme.trim().to_string(),
            terms: vec![],
            principal: vec![],
            blocks: vec![],
            metadata: None,
            location: token.locations(),
        }
    }

    /// Adds a term, and reconciles the item's location with it
    pub(crate) fn add_term(&mut self, term: Vec<Inline>) {
        for inline in &term {
            self.location = Location::reconcile(self.location.clone(), inline.locations().clone());
        }
        self.terms.push(term)
    }

    /// The terms being described, each a list of inlines
    pub fn terms(&self) -> Vec<Vec<Inline>> {
        self.terms.clone()
    }

    /// The description's text
    pub fn principal(&self) -> Vec<Inline> {
        self.principal.clone()
    }

    pub(crate) fn add_inline(&mut self, inline: Inline) {
        self.principal.push(inline)
    }

    /// Where the item starts and ends in the source
    pub fn locations(&self) -> Vec<Location> {
        self.location.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callout_lists_can_be_created() {
        let list = List::new(ListVariant::Callout, "<1>".to_string(), vec![]);
        assert_eq!(list.marker, "<1>");
    }

    #[test]
    fn list_markers_are_kept_as_written() {
        let list = List::new(ListVariant::Ordered, "  .. ".to_string(), vec![]);
        assert_eq!(list.marker, "..");
    }
}
