//! The crate's error types

/// Any of the crate's errors, for callers that don't need to tell them apart early
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum AsciidocrError {
    /// Scanning the source failed
    #[error(transparent)]
    Scanner(#[from] ScannerError),
    /// Parsing failed
    #[error(transparent)]
    Parser(#[from] ParserError),
    /// Building the graph failed
    #[error(transparent)]
    Asg(#[from] AsgError),
    /// Building the graph without the parser failed
    #[error(transparent)]
    Build(#[from] BuildError),
    /// Rendering the graph failed
    #[error(transparent)]
    Conversion(#[from] ConversionError),
    /// Reading or writing failed
    #[error(transparent)]
    IOError(#[from] std::io::Error),
}

/// Why the source couldn't be scanned into tokens
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum ScannerError {
    /// A token couldn't be made
    #[error(transparent)]
    Token(#[from] TokenError),
    /// An include tag line (`tag::name[]`) isn't written correctly; holds the line number and the
    /// text
    #[error("Line {0}: Invalid include tag pattern: {1}")]
    TagError(usize, String),
}

/// Why a document couldn't be parsed. Most problems in a document only log a warning; these are
/// the ones that stop the conversion
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum ParserError {
    /// The scanner failed
    #[error(transparent)]
    Scanner(#[from] ScannerError),
    /// A block couldn't be built
    #[error(transparent)]
    Block(#[from] BlockError),
    /// The graph couldn't be built
    #[error(transparent)]
    Asg(#[from] AsgError),
    /// A token the parser can't use yet (an email address); holds the line number and what it is
    #[error("Line {0}: Unexpected token: {1}")]
    UnexpectedToken(usize, String),
    /// Verbatim text ended without having started, on this line
    #[error("Line {0}: Invalid open_parse_after_as_text_type occurance")]
    OpenParse(usize),
    /// A delimited block was closed that wasn't open; holds the line number
    #[error("Line {0}: Attempted to close a non-existent delimited block")]
    DelimitedBlock(usize),
    /// The parser expected a delimited block, on this line, and found something else
    #[error("Line {0}: Unexpected block in Block::ParentBlock")]
    ParentBlock(usize),
    /// An included file (or, in some cases, another target) couldn't be found; holds the line
    /// number and the target
    #[error("Line {0}: Unable to resolve target: {1:?}")]
    TargetResolution(usize, String),
    /// The parser ran out of open blocks, on this line
    #[error("Line {0}: Tried to add last block when block stack was empty.")]
    BlockStack(usize),
    /// Something the parser didn't expect; holds the line number and a description
    #[error("Line {0}: error: {1}")]
    InternalError(usize, String),
    /// An attribute list couldn't be read; holds the line number and a description
    #[error("Line {0}: Attribute error: {1}")]
    AttributeError(usize, String),
}

/// Why a graph couldn't be written as DOCX
#[cfg(feature = "docx")]
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum DocxRenderError {
    /// An image couldn't be read, or isn't in a format the backend reads (BMP, GIF, JPEG, PNG
    /// or TIFF); holds its path and the reason. Rendering warns and leaves the image out, so it
    /// doesn't return this
    #[error("Docx error: unable to read image {0:?}: {1}")]
    ImageError(String, std::io::Error),
    /// A table's column count isn't a number
    #[error("Docx error: Invalid column designation")]
    ColumnError,
    /// The DOCX file (a zip archive) couldn't be put together; holds the reason
    #[error("Docx error: error writing file")]
    ZipFileError(#[source] std::io::Error),
    /// The graph has a block the DOCX backend can't render
    #[error("Docx error: {0} blocks are not supported")]
    UnsupportedBlock(String),
}

/// Why a graph couldn't be rendered
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum ConversionError {
    /// The output file couldn't be created; holds its path and the reason
    #[cfg(feature = "docx")]
    #[error("Unable to create {0:?}: {1}")]
    OutputFile(std::path::PathBuf, std::io::Error),
    /// The graph couldn't be written as DOCX
    #[cfg(feature = "docx")]
    #[error(transparent)]
    DocxRender(#[from] DocxRenderError),
    /// An HTML template failed to render
    #[error(transparent)]
    MiniJinja(#[from] minijinja::Error),
}

/// Why a block couldn't be added to the graph
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum AsgError {
    /// A block couldn't be added
    #[error(transparent)]
    Block(#[from] BlockError),
}

/// Why a [`DocumentBuilder`](crate::graph::build::DocumentBuilder) couldn't make a graph. Each
/// `line` is the one the block was given, if it was
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum BuildError {
    /// The `doctype` attribute has a value that isn't supported
    #[error("The \"{0}\" document type isn't supported")]
    Doctype(String),
    /// A section or heading has a level there isn't: more than 5, or 0 for a heading
    #[error("{}A heading can't have level {level}", at_line(.line))]
    HeadingLevel {
        /// Where it is
        line: Option<usize>,
        /// The level it has
        level: usize,
    },
    /// A section has level 0, which only a book's parts have
    #[error("{}Only a book can have sections with level 0", at_line(.line))]
    PartOutsideBook {
        /// Where it is
        line: Option<usize>,
    },
    /// A section is in one that doesn't have a higher level
    #[error("{}A section with level {level} can't be in one with level {parent}", at_line(.line))]
    SubsectionLevel {
        /// Where it is
        line: Option<usize>,
        /// The level it has
        level: usize,
        /// The level of the section it is in
        parent: usize,
    },
    /// A section is in a block that isn't one, such as a list item
    #[error("{}A section can only be in another section, or in none", at_line(.line))]
    SectionInBlock {
        /// Where it is
        line: Option<usize>,
    },
    /// A table has no columns, or too many
    #[error("A table can't have {0} columns")]
    TableColumns(usize),
    /// A table's row doesn't have a cell for each column
    #[error("{}A row has {cells} cells, but its table has {columns} columns", at_line(.line))]
    TableRow {
        /// Where it is
        line: Option<usize>,
        /// How many cells it has
        cells: usize,
        /// How many it should have
        columns: usize,
    },
    /// The blocks couldn't be put together
    #[error(transparent)]
    Asg(#[from] AsgError),
}

/// How a message about a line starts, if there is one
fn at_line(line: &Option<usize>) -> String {
    line.map_or(String::new(), |line| format!("Line {line}: "))
}

/// Why blocks couldn't be put together. These point to a problem in the parser or an unusual
/// combination of blocks
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum BlockError {
    /// A list item had no list to go in
    #[error("Attempted to push dangling ListItem to parent block")]
    DanglingList,
    /// Something was added to a list item when no list was open
    #[error("Attempted to add to a list item when no list is open")]
    NoOpenList,
    /// Something other than a cell was added to a table
    #[error("Attempted to add something other than a TableCell to a Table")]
    TableCell,
    /// This kind of block can't hold what was added to it; holds the kind
    #[error("push_block not implemented for {0}")]
    NotImplemented(String),
    /// An operation for one kind of block was used on another
    #[error("Incorrect function call: consolidate_table_info on non-table block")]
    IncorrectCall,
    /// A block has no location
    #[error("Missing location information for block")]
    Location,
    /// A block was made from a token that doesn't start one
    #[error("Tried to create a block from an invalid Token")]
    InvalidToken,
    /// This kind of block can't have attributes; holds the kind
    #[error("Blocks of type {0} do not accept metadata")]
    InvalidMetadata(String),
}

/// Why a token couldn't be made
#[derive(thiserror::Error, PartialEq, Debug)]
#[non_exhaustive]
pub enum TokenError {
    /// A character was taken for a block delimiter that isn't one
    #[error("Invalid character match to produce block TokenType")]
    CharacterMatch,
}

impl ScannerError {
    /// The line the problem is on, if it is known
    pub fn line(&self) -> Option<usize> {
        match self {
            ScannerError::TagError(line, _) => Some(*line),
            ScannerError::Token(_) => None,
        }
    }
}

impl ParserError {
    /// The line the problem is on, if it is known
    pub fn line(&self) -> Option<usize> {
        match self {
            ParserError::Scanner(error) => error.line(),
            ParserError::Block(_) | ParserError::Asg(_) => None,
            ParserError::UnexpectedToken(line, _)
            | ParserError::OpenParse(line)
            | ParserError::DelimitedBlock(line)
            | ParserError::ParentBlock(line)
            | ParserError::TargetResolution(line, _)
            | ParserError::BlockStack(line)
            | ParserError::InternalError(line, _)
            | ParserError::AttributeError(line, _) => Some(*line),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_give_their_line() {
        let scanner = ScannerError::TagError(3, "x".into());
        assert_eq!(ParserError::Scanner(scanner).line(), Some(3));
        let missing = ParserError::TargetResolution(7, "a.adoc".into());
        assert_eq!(missing.line(), Some(7));
        assert_eq!(ParserError::Block(BlockError::Location).line(), None);
    }

    #[test]
    fn attribute_error_shows_line_and_description() {
        let error = ParserError::AttributeError(5, "foo does not contain a named attribute".into());
        assert_eq!(
            error.to_string(),
            "Line 5: Attribute error: foo does not contain a named attribute"
        );
    }
}
