//! The graph of a whole document

use super::references::{Documents, could_be_title, title_target};
use crate::graph::attributes::Attributes;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;

use crate::errors::{AsciidocrError, AsgError};
use crate::parser::Parser;
use crate::scanner::Scanner;

use super::blocks::Block;
use super::ids::{IdSettings, TakenIds, title_for_id};
use super::inlines::Inline;
use super::sections;
use super::toc::TocAttributes;
use super::{NodeTypes, header::Header, location::Location, word_count};

/// The kind of document, as the header's `:doctype:` entry says
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Doctype {
    /// An article, the default
    #[default]
    Article,
    /// A book, whose level 0 sections are its parts
    Book,
}

impl Doctype {
    /// The one that a value of the `doctype` attribute asks for, if it is supported
    pub(crate) fn from_attribute(value: &str) -> Option<Self> {
        match value {
            "" | "article" => Some(Doctype::Article),
            "book" => Some(Doctype::Book),
            _ => None,
        }
    }
}

/// Abstract Syntax Graph used to represent an asciidoc document
/// roughly meaning to follow the "official" schema:
/// <https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-lang/-/blob/main/asg/schema.json>
#[derive(Serialize, Debug)]
#[non_exhaustive]
pub struct Asg {
    /// This is always "document"
    pub name: String,
    #[serde(rename = "type")]
    /// This is always "block"
    pub node_type: NodeTypes,
    /// The document's attributes (`:name: value`), present when it has a header
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attributes: Option<HashMap<String, String>>, // the value can also be a bool; deal with this later
    /// The kind of document. (The JSON output has it only as the `doctype` attribute, as the
    /// ASG schema has no field for it.)
    #[serde(skip)]
    pub doctype: Doctype,
    /// The `lang` attribute, which a document without a header has no `attributes` to say
    #[serde(skip)]
    pub(crate) language: Option<String>,
    /// What the header says about a table of contents (see [`toc`](super::toc))
    #[serde(skip)]
    pub(crate) toc: TocAttributes,
    /// The document header, if it has a title
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
    #[serde(skip)]
    /// Essentially optional (empty string for convenience), useful when creating things like
    /// footnote references
    document_id: String,
    #[serde(skip)]
    /// Has of all IDs in the document, and the references they point to
    document_id_hash: HashMap<String, Vec<Inline>>,
    #[serde(skip)]
    /// The IDs given to inline text
    pub(crate) inline_ids: HashSet<String>,
    #[serde(skip)]
    /// The directory the document is in, from which backends that read its targets (images)
    /// find them; empty, for the current directory, if the document isn't a file. With none, no
    /// files are read
    pub(crate) base_directory: Option<PathBuf>,
    #[serde(skip)]
    /// The files this document is made of, for cross references to them
    pub(crate) documents: Documents,
    /// Document contents (none is no `blocks`, as in the AsciiDoc TCK)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// Marks the start and end of document
    pub location: Vec<Location>,
}

/// What cross references to an ID show (`[[id,text]]`, or `reftext=`)
pub(crate) struct ReferenceText {
    pub(crate) id: String,
    /// as written
    pub(crate) text: String,
    pub(crate) line: usize,
}

impl Default for Asg {
    fn default() -> Self {
        Self::new()
    }
}

impl std::str::FromStr for Asg {
    type Err = AsciidocrError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Parser::default().parse(Scanner::new(s))?)
    }
}

impl Asg {
    /// An empty document
    pub fn new() -> Self {
        Asg {
            name: "document".to_string(),
            node_type: NodeTypes::Block,
            attributes: None,
            doctype: Doctype::default(),
            language: None,
            toc: TocAttributes::default(),
            header: None,
            document_id: "".to_string(),
            document_id_hash: HashMap::new(),
            inline_ids: HashSet::new(),
            base_directory: None,
            documents: Documents::default(),
            blocks: vec![],
            location: vec![Location::default()],
        }
    }

    /// Does what can only be done once all the blocks are in the graph: section IDs and kinds, and
    /// then cross references and locations. `resolve_references` is for what has to be parsed for
    /// that (reference text, and cross references by title). It is given the reference text in
    /// inline anchors, and comes after the IDs are known, but before cross references take their
    /// text from them
    pub(crate) fn finish<E>(
        &mut self,
        attributes: &Attributes,
        resolve_references: impl FnOnce(&mut Self, Vec<ReferenceText>) -> Result<(), E>,
    ) -> Result<(), E> {
        self.generate_section_ids(attributes);
        self.classify_sections(attributes);
        let inline_texts = self.collect_inline_ids();
        resolve_references(self, inline_texts)?;
        self.consolidate();
        Ok(())
    }

    /// Standardizes the graph into the "official" ASG format. Since we keep an intermediate
    /// representation that differs slightly (e.g., see footnotes), we need to do this ahead of
    /// JSON or (eventually) "asciidoctor-style" HTML output.
    fn consolidate(&mut self) {
        self.consolidate_locations();
        self.consolidate_xrefs();
    }

    /// Notes an attribute from the header that the document has a place of its own for: its
    /// language, and what its table of contents is like. With no value, it is unset
    pub(crate) fn note_header_attribute(&mut self, name: &str, value: Option<&str>) {
        match name {
            "lang" => self.language = value.map(str::to_string),
            _ => self.toc.note(name, value),
        }
    }

    pub(crate) fn add_header(&mut self, header: Header, attributes: &Attributes) {
        // add document_id if there is one
        self.document_id = header.document_id();
        self.header = Some(header);
        // always add attributes if there is a header, even if empty
        self.attributes = Some(attributes.values().clone());
    }

    /// Adds a block (tree) to the "root" of the document
    pub(crate) fn push_block(&mut self, mut block: Block) -> Result<(), AsgError> {
        block.consolidate_locations();
        block.take_title_anchors();
        self.document_id_hash.extend(block.id_hashes());
        if sections::demote_special_part(&mut block, self.doctype) {
            self.blocks.push(block);
        } else if block.is_section() {
            if let Some(possible_section) = self.blocks.last_mut() {
                // only a (higher-level) section can contain this section; other blocks that take
                // children (sidebars, examples, tables, etc.) are complete once they get here
                if possible_section.is_section() && possible_section.takes_block_of_type(&block) {
                    possible_section.push_block(block)?;
                } else {
                    self.blocks.push(block);
                }
            } else {
                self.blocks.push(block);
            }
        } else {
            self.blocks.push(block)
        }
        Ok(())
    }

    /// Says what each section is in the document (see [`sections`])
    fn classify_sections(&mut self, attributes: &Attributes) {
        sections::classify(&mut self.blocks, self.doctype, attributes);
    }

    /// Generates IDs for the sections that weren't given one, as the document's attributes
    /// (`sectids`, `idprefix`, `idseparator`) ask, so that the backends can use them, and cross
    /// references to them find the section's title. They aren't part of the JSON (TCK) output.
    fn generate_section_ids(&mut self, attributes: &Attributes) {
        let settings = IdSettings::from_attributes(attributes);
        let mut taken = TakenIds::default();
        let mut titles = HashMap::new();
        for block in self.blocks.iter_mut() {
            block.generate_section_ids(&settings, &mut taken, &mut titles);
        }
        // (unique, so these don't replace the explicit IDs)
        for (id, title) in titles {
            self.document_id_hash.entry(id).or_insert(title);
        }
    }

    /// Notes the IDs in inline text, for cross references to them. Returns the reference text of
    /// those that have it
    fn collect_inline_ids(&mut self) -> Vec<ReferenceText> {
        fn collect(inline: &mut Inline, found: &mut Vec<(String, Option<ReferenceText>)>) {
            if let Some(id) = inline.id() {
                found.push((id.to_string(), inline.reference_text()));
            }
            for child in inline.children_mut() {
                collect(child, found);
            }
        }
        let mut found = vec![];
        for block in self.blocks.iter_mut() {
            for inline in block.inlines_mut() {
                collect(inline, &mut found);
            }
        }
        let mut terms = HashMap::new();
        for block in &self.blocks {
            block.anchored_terms(&mut terms);
        }
        let mut texts = vec![];
        for (id, text) in found {
            // (a block, or an earlier inline, with the same ID keeps it)
            if !self.document_id_hash.contains_key(&id) {
                let term = terms.remove(&id).unwrap_or_default();
                self.document_id_hash.insert(id.clone(), term);
                texts.extend(text);
            }
            self.inline_ids.insert(id);
        }
        texts
    }

    /// The ID, reference text (as written) and line of each block that has reference text
    pub(crate) fn reference_texts(&self) -> Vec<ReferenceText> {
        fn collect(blocks: &[Block], texts: &mut Vec<ReferenceText>) {
            for block in blocks {
                if let Some(metadata) = block.metadata()
                    && let Some(id) = block.section_id().or_else(|| block.id())
                    && let Some(text) = metadata.attributes.get("reftext")
                    && !text.is_empty()
                {
                    texts.push(ReferenceText {
                        id,
                        text: text.clone(),
                        line: metadata.line.max(1),
                    });
                }
                collect(block.child_blocks(), texts);
            }
        }
        let mut texts = vec![];
        collect(&self.blocks, &mut texts);
        texts
    }

    /// Makes cross references to this ID show this text
    pub(crate) fn set_reference_text(&mut self, id: String, text: Vec<Inline>) {
        self.document_id_hash.insert(id, text);
    }

    /// The targets of cross references that aren't IDs but could be titles, each with the line it is
    /// first on
    pub(crate) fn unresolved_titles(&mut self) -> HashMap<String, usize> {
        let mut titles = HashMap::new();
        let ids = &self.document_id_hash;
        for block in self.blocks.iter_mut() {
            for inline in block.inlines_mut() {
                inline.for_each_xref(&mut |xref| {
                    let target = title_target(&xref.target);
                    if could_be_title(target) && !ids.contains_key(target) {
                        let line = xref.first_line();
                        titles.entry(target.to_string()).or_insert(line);
                    }
                });
            }
        }
        titles
    }

    /// Makes the cross references with these targets go to what has that title or reference text,
    /// given the text of each as it would be in a title. The first in the document counts
    pub(crate) fn resolve_titles(&mut self, titles: &HashMap<String, String>) {
        fn collect(blocks: &[Block], ids: &mut Vec<String>) {
            for block in blocks {
                ids.extend(block.section_id().or_else(|| block.id()));
                collect(block.child_blocks(), ids);
            }
        }
        let mut ids = vec![];
        collect(&self.blocks, &mut ids);
        // (then those of inline text, in an order that is always the same)
        let mut inline_ids: Vec<String> = self.inline_ids.iter().cloned().collect();
        inline_ids.sort();
        ids.extend(inline_ids);
        let mut by_title = HashMap::new();
        for id in ids {
            if let Some(title) = self.document_id_hash.get(&id) {
                by_title.entry(title_for_id(title)).or_insert(id);
            }
        }
        for block in self.blocks.iter_mut() {
            for inline in block.inlines_mut() {
                inline.for_each_xref(&mut |xref| {
                    let title = titles.get(title_target(&xref.target));
                    let id = title
                        .filter(|title| !title.is_empty())
                        .and_then(|title| by_title.get(title));
                    if let Some(id) = id {
                        xref.target = id.clone();
                    }
                });
            }
        }
    }

    /// Consolidates location information about the tree
    pub(crate) fn consolidate_locations(&mut self) {
        if let Some(last_block) = self.blocks.last_mut() {
            self.location = Location::reconcile(self.location.clone(), last_block.locations())
        } else {
            // if there is only a header, for example, or nothing
            if let Some(header) = &self.header {
                self.location = Location::reconcile(self.location.clone(), header.location.clone())
            }
        }
    }

    /// If possible, puts the title text of a given referenced element into the xref Inline so that
    /// the relevant text is displayed as a part of the link; if the xref is missing or not a
    /// title, notify the user
    fn consolidate_xrefs(&mut self) {
        // one to the document itself (`xref:main.adoc[]`) has no ID, and shows its title
        let title = self.header.as_ref().map(|header| header.title.clone());
        self.document_id_hash
            .insert(String::new(), title.unwrap_or_default());
        for block in self.blocks.iter_mut() {
            for inline in block.inlines_mut() {
                // easier to push the matching down to the Inline enum
                inline.attempt_xref_standardization(&self.document_id_hash, &self.documents);
            }
        }
    }

    /// The number of words in the document's text (its titles included), not counting markup or
    /// comments. Words are counted as LibreOffice counts them: dashes separate them, and each
    /// Chinese, Japanese or Korean character is one.
    pub fn word_count(&self) -> usize {
        let title = self
            .header
            .as_ref()
            .map_or(0, |header| word_count::count_run(&header.title));
        title
            + self
                .blocks
                .iter()
                .map(word_count::count_block)
                .sum::<usize>()
    }
}
