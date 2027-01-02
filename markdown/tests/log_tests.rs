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
            "a\n\n> b\n> c\n\nd [e](#f)\n",
            vec!["Line 6: Unable to find xref: f"],
        ),
        ("a[^1] b[^1]\n\n[^1]: c\n", vec![]),
        (
            "a[^1]\n\n[^1]: b\n\n    c\n",
            vec!["Line 3: The footnote [^1] is made one paragraph, as it can only be text"],
        ),
        (
            "a[^1]\n\n[^1]:\n    * b\n",
            vec!["Line 3: The footnote [^1] is made one paragraph, as it can only be text"],
        ),
        (
            "a[^1] b[^2]\n\n[^1]: c[^2]\n[^2]: d <b>\n",
            vec![
                "Line 3: A footnote can't be in another; leaving out [^2]",
                "Line 4: HTML can't be converted; leaving out <b>",
            ],
        ),
        (
            "a[^1]\n\n[^1]: b\n[^1]: c\n[^D]: e\n",
            vec![
                "Line 4: There is another footnote [^1] before this one; leaving it out",
                "Line 5: Nothing refers to the footnote [^D]; leaving it out",
            ],
        ),
        (
            "* * * * * * * * 1. a\n",
            vec!["Line 1: A list in 8 lists or quotes is made a paragraph"],
        ),
        (
            "a[^1]\n\n* * * * * * * * * b\n\n                    [^1]: c\n",
            vec!["Line 3: A list in 8 lists or quotes is made a paragraph"],
        ),
        (
            "> > > > > > > > > a\n",
            vec!["Line 1: A quote in 8 lists or quotes is made a paragraph"],
        ),
        (
            "a\n![b]() c\n",
            vec!["Line 2: An image has no address; leaving it out"],
        ),
    ] {
        to_graph(markdown, &Options::default()).unwrap();
        let logged: Vec<String> = std::iter::from_fn(|| logger.pop())
            .map(|record| record.args().to_string())
            .collect();
        assert_eq!(logged, expected, "{markdown}");
    }

    // in a part of a file, the lines are the file's
    asciidocr_markdown::inlines("a\n<b>\n", 7, &Options::default());
    let logged = logger.pop().unwrap();
    assert_eq!(
        logged.args(),
        "Line 8: HTML can't be converted; leaving out <b>"
    );

    let mut options = Options::default();
    options.shift_headings = 2;
    to_graph("# T\n\n##### A\n", &options).unwrap();
    let logged = logger.pop().unwrap();
    assert_eq!(
        logged.args(),
        "Line 3: A heading with level 6 is taken for one with 5"
    );
}
