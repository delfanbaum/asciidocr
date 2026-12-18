//! The colors and styles, which are the terminal's own named colors so that its theme applies

use anstyle::{AnsiColor, Color, Style};

const fn colored(color: AnsiColor) -> Style {
    Style::new().fg_color(Some(Color::Ansi(color)))
}

pub(super) const PLAIN: Style = Style::new();
pub(super) const DIM: Style = Style::new().dimmed();
pub(super) const BOLD: Style = Style::new().bold();
pub(super) const ITALIC: Style = Style::new().italic();
pub(super) const UNDERLINE: Style = Style::new().underline();

pub(super) const HEADING: Style = colored(AnsiColor::Green).bold();
pub(super) const TITLE: Style = colored(AnsiColor::Green);
pub(super) const EMPHASIS: Style = colored(AnsiColor::Magenta).italic();
pub(super) const STRONG: Style = colored(AnsiColor::Blue).bold();
pub(super) const CODE: Style = colored(AnsiColor::Red);
pub(super) const HIGHLIGHT: Style = colored(AnsiColor::Yellow).invert();
pub(super) const LINK: Style = colored(AnsiColor::Cyan).underline();
pub(super) const FOOTNOTE: Style = colored(AnsiColor::Cyan);
pub(super) const BULLET: Style = colored(AnsiColor::Yellow);
pub(super) const SIDEBAR: Style = colored(AnsiColor::Yellow);
pub(super) const QUOTE: Style = colored(AnsiColor::Blue);
pub(super) const VERSE: Style = colored(AnsiColor::Yellow);

pub(super) const NOTE: Style = colored(AnsiColor::Blue);
pub(super) const TIP: Style = colored(AnsiColor::Green);
pub(super) const IMPORTANT: Style = colored(AnsiColor::Magenta);
pub(super) const CAUTION: Style = colored(AnsiColor::Yellow);
pub(super) const WARNING: Style = colored(AnsiColor::Red);

/// One style on top of another: its colors replace those underneath, and its effects add to them
pub(super) fn over(base: Style, top: Style) -> Style {
    base.fg_color(top.get_fg_color().or(base.get_fg_color()))
        .bg_color(top.get_bg_color().or(base.get_bg_color()))
        .effects(base.get_effects() | top.get_effects())
}
