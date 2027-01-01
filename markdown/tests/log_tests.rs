//! What is reported. (The logger can only be started once in a process, so this is one test)
use asciidocr_markdown::{Options, to_graph};
use logtest::Logger;

#[test]
fn test_warnings() {
    let mut logger = Logger::start();
    for (markdown, expected) in [
        (
            "# T\n\na\n\n# A\n",
            vec!["Line 5: A # heading that isn't the title is taken for a ##"],
        ),
        (
            "a\n<b>c</b>",
            vec!["Line 2: HTML can't be converted; leaving out <b>"],
        ),
        (
            "<div>\na\n</div>\n",
            vec!["Line 1: HTML can't be converted; leaving it out"],
        ),
        ("a <!-- b -->\n\n<!-- c -->\n", vec![]),
        (
            "a\n\n* b\n  * c\n\nd [e](#f)\n",
            vec![
                "Line 3: A list can't be converted yet; leaving it out",
                "Line 6: Unable to find xref: f",
            ],
        ),
        (
            "a[^1]\n\n[^1]: b\n",
            vec![
                "Line 1: A footnote can't be converted yet; leaving out [^1]",
                "Line 3: A footnote can't be converted yet; leaving it out",
            ],
        ),
        (
            "![a](b.png)\n",
            vec!["Line 1: An image can't be converted yet; leaving it out"],
        ),
    ] {
        to_graph(markdown, &Options::default()).unwrap();
        let logged: Vec<String> = std::iter::from_fn(|| logger.pop())
            .map(|record| record.args().to_string())
            .collect();
        assert_eq!(logged, expected, "{markdown}");
    }
}
