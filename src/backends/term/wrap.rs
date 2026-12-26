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

/// Splits preformatted text into its lines, as written
pub(super) fn split_lines(runs: &[Run]) -> Vec<Vec<Run>> {
    let mut lines = vec![vec![]];
    for run in runs {
        if run.hard_break {
            lines.push(vec![]);
            continue;
        }
        for (index, text) in run.text.split('\n').enumerate() {
            if index > 0 {
                lines.push(vec![]);
            }
            if !text.is_empty() {
                let line = if run.line > 0 { run.line + index } else { 0 };
                if let Some(last) = lines.last_mut() {
                    last.push(Run {
                        text: text.to_string(),
                        line,
                        ..run.clone()
                    });
                }
            }
        }
    }
    lines
}

/// Cuts a preformatted line that is too long into pieces, each after the first this much
/// narrower (for what goes in front of it). With `at_words`, pieces end at spaces where they can.
/// Leading and inner spaces are kept
pub(super) fn cut(runs: &[Run], width: usize, hang: usize, at_words: bool) -> Vec<Line> {
    // each character with the run it is from
    let characters: Vec<(char, usize)> = runs
        .iter()
        .enumerate()
        .flat_map(|(index, run)| run.text.chars().map(move |c| (c, index)))
        .collect();
    let mut lines = vec![];
    let mut start = 0;
    loop {
        let room = if start == 0 {
            width
        } else {
            width.saturating_sub(hang)
        }
        .max(1);
        let mut used = 0;
        let mut end = start;
        while end < characters.len() {
            let columns = characters[end].0.width().unwrap_or(0);
            if end > start && used + columns > room {
                break;
            }
            used += columns;
            end += 1;
        }
        let mut next = end;
        if at_words && end < characters.len() {
            // the last space that has text before it
            let text_starts = (start..end).find(|at| characters[*at].0 != ' ');
            if let Some(space) = text_starts
                .and_then(|first| (first + 1..=end).rev().find(|at| characters[*at].0 == ' '))
            {
                end = space;
                next = space + 1;
            }
        }
        let mut pieces: Vec<Run> = vec![];
        let mut last_index = None;
        for (character, index) in &characters[start..end] {
            if last_index != Some(*index) {
                pieces.push(Run {
                    text: String::new(),
                    ..runs[*index].clone()
                });
                last_index = Some(*index);
            }
            if let Some(piece) = pieces.last_mut() {
                piece.text.push(*character);
            }
        }
        lines.push(Line::new(pieces));
        if next >= characters.len() {
            return lines;
        }
        start = next;
    }
}
