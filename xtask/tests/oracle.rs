//! What `cargo xtask oracle` reads out of the tests.

use xtask::oracle::{missing, read};

const OUTPUT: &str = "    oracle file: word/a.docx\noracle picture: 0.02% fixtures/oracle/word/a.docx/pixels/0@1.png\n\
                      oracle file: word/a.docx\noracle picture: 0% b.png\nother words\n    oracle file: pdf/b 1.pdf\n";
const MANIFEST: &str =
    "| File | Original name |\n|---|---|\n| pdf/b 1.pdf | b |\n| word/a.docx | a |\n| word/c.docx | c |\n";

#[test]
fn files_are_counted_once_and_the_worst_picture_is_named() {
    let report = read(OUTPUT);
    assert_eq!((report.files.len(), report.pictures), (2, 2));
    assert_eq!(report.worst, (0.02, "fixtures/oracle/word/a.docx/pixels/0@1.png".to_owned()));
}

#[test]
fn a_corpus_file_no_test_compared_is_a_finding() {
    assert_eq!(missing(MANIFEST, &read(OUTPUT)), ["word/c.docx"]);
    // Tests that printed nothing have compared nothing
    assert_eq!(missing(MANIFEST, &read("")).len(), 3);
}

#[test]
fn a_share_that_is_no_number_is_the_worst() {
    let report = read("oracle picture: ?% x.png\noracle picture: 1% y.png\n");
    assert_eq!(report.worst, (f64::INFINITY, "x.png".to_owned()));
}
