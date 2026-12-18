//! Fitting runs of text into lines

use unicode_width::UnicodeWidthChar;

use super::line::{Line, Run};

/// A stretch of text that a line can't be broken in, and the space before it
struct Word {
    space: Option<Run>,
    runs: Vec<Run>,
}

enum Piece {
    Word(Word),
    Break,
}

fn pieces(runs: &[Run]) -> Vec<Piece> {
    let mut pieces = vec![];
    let mut word: Vec<Run> = vec![];
    let mut space: Option<Run> = None;
    fn end_word(pieces: &mut Vec<Piece>, word: &mut Vec<Run>, space: &mut Option<Run>) {
        if !word.is_empty() {
            pieces.push(Piece::Word(Word {
                space: space.take(),
                runs: std::mem::take(word),
            }));
        }
    }
    for run in runs {
        if run.hard_break {
            end_word(&mut pieces, &mut word, &mut space);
            space = None;
            pieces.push(Piece::Break);
            continue;
        }
        let mut line = run.line;
        let mut text = String::new();
        let part = |text: &mut String, line: usize| Run {
            text: std::mem::take(text),
            line,
            ..run.clone()
        };
        for character in run.text.chars() {
            // (a no-break space is part of its word)
            if matches!(character, ' ' | '\n') {
                if !text.is_empty() {
                    word.push(part(&mut text, line));
                }
                end_word(&mut pieces, &mut word, &mut space);
                if space.is_none() {
                    space = Some(Run {
                        text: " ".to_string(),
                        line: 0,
                        ..run.clone()
                    });
                }
                if character == '\n' && line > 0 {
                    line += 1;
                }
            } else if is_wide(character) {
                // Chinese and Japanese text has no spaces to break at
                if !text.is_empty() {
                    word.push(part(&mut text, line));
                }
                end_word(&mut pieces, &mut word, &mut space);
                text.push(character);
                word.push(part(&mut text, line));
                end_word(&mut pieces, &mut word, &mut space);
            } else {
                text.push(character);
            }
        }
        if !text.is_empty() {
            word.push(part(&mut text, line));
        }
    }
    end_word(&mut pieces, &mut word, &mut space);
    pieces
}

fn is_wide(character: char) -> bool {
    character.width() == Some(2) && character.is_alphabetic()
}

/// Wraps prose: runs of spaces and newlines are one space, lines break at spaces, and a word
/// longer than a line is cut
pub(super) fn wrap(runs: &[Run], width: usize) -> Vec<Line> {
    let width = width.max(1);
    let mut lines = vec![];
    let mut current: Vec<Run> = vec![];
    let mut used = 0;
    for piece in pieces(runs) {
        let word = match piece {
            Piece::Word(word) => word,
            Piece::Break => {
                lines.push(Line::new(std::mem::take(&mut current)));
                used = 0;
                continue;
            }
        };
        let length: usize = word.runs.iter().map(Run::width).sum();
        let space = usize::from(word.space.is_some() && used > 0);
        if used > 0 && used + space + length > width {
            lines.push(Line::new(std::mem::take(&mut current)));
            used = 0;
        } else if space > 0 {
            current.extend(word.space);
            used += 1;
        }
        for run in word.runs {
            push_cut(run, width, &mut lines, &mut current, &mut used);
        }
    }
    if !current.is_empty() {
        lines.push(Line::new(current));
    }
    lines
}

/// Adds a run to the current line, continuing on more lines if it doesn't fit
fn push_cut(
    run: Run,
    width: usize,
    lines: &mut Vec<Line>,
    current: &mut Vec<Run>,
    used: &mut usize,
) {
    let mut text = String::new();
    for character in run.text.chars() {
        let columns = character.width().unwrap_or(0);
        if *used > 0 && *used + columns > width {
            if !text.is_empty() {
                current.push(Run {
                    text: std::mem::take(&mut text),
                    ..run.clone()
                });
            }
            lines.push(Line::new(std::mem::take(current)));
            *used = 0;
        }
        text.push(character);
        *used += columns;
    }
    if !text.is_empty() {
        current.push(Run { text, ..run });
    }
}
