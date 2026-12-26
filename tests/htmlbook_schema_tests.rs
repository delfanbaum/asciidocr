//! HTMLBook output against the HTMLBook schema.
//!
//! The schema isn't in this repository, and the test needs `xmllint`, so it is ignored by default.
//! CI runs it against the latest <https://github.com/oreillymedia/HTMLBook>; to run it here:
//!
//! ```console
//! HTMLBOOK_SCHEMA=path/to/HTMLBook/schema cargo test --test htmlbook_schema_tests -- --ignored
//! ```
//!
//! Only books are checked, as the schema describes nothing else. The documents are in
//! `tests/data/htmlbook-schema/`; a new feature of the HTMLBook backend belongs in one of them.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use asciidocr::{backends::htmlbook::render_htmlbook, parser::Parser, scanner::Scanner};

/// The one thing XHTML asks for and the schema rejects
const CHARSET: &str = "<meta charset=\"UTF-8\"/>";

/// Where an import of the schema points on the web, which we'd rather not ask for on every run
const XML_XSD_URL: &str = "http://www.w3.org/2001/xml.xsd";

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
#[ignore = "needs xmllint and the HTMLBook schema; see the module docs"]
fn test_books_match_the_htmlbook_schema() {
    let schema = env::var_os("HTMLBOOK_SCHEMA")
        .map(PathBuf::from)
        .expect("set HTMLBOOK_SCHEMA to the `schema` directory of oreillymedia/HTMLBook");
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&schema, &dir.path().join("schema"));
    // the copy of xml.xsd that comes with the schema
    let xlink = dir.path().join("schema/svg/xlink.xsd");
    let imports = fs::read_to_string(&xlink).unwrap();
    fs::write(&xlink, imports.replace(XML_XSD_URL, "xml.xsd")).unwrap();

    let mut documents = vec![];
    for entry in fs::read_dir("tests/data/htmlbook-schema").unwrap() {
        let source = entry.unwrap().path();
        let graph = Parser::new_no_target_resolution(source.clone())
            .parse(Scanner::new(&fs::read_to_string(&source).unwrap()))
            .unwrap();
        let html = render_htmlbook(&graph).unwrap();
        assert_eq!(html.matches(CHARSET).count(), 1, "{html}");
        let document = dir
            .path()
            .join(source.file_name().unwrap())
            .with_extension("html");
        fs::write(&document, html.replace(CHARSET, "")).unwrap();
        documents.push(document);
    }
    assert!(!documents.is_empty());

    // all at once: reading the schema is most of the work
    let output = Command::new("xmllint")
        .args(["--nonet", "--noout", "--schema"])
        .arg(dir.path().join("schema/htmlbook.xsd"))
        .args(&documents)
        .output()
        .expect("xmllint (from libxml2) should be installed");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
