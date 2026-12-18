//! Handing text to the pager on the person's machine, much as `bat` does. We don't page
//! ourselves

use std::{
    env,
    ffi::OsStr,
    io::{self, Write},
    path::Path,
    process::{Child, Command, Stdio},
};

/// A pager to run
#[derive(Debug, PartialEq, Eq)]
pub struct Pager {
    pub program: String,
    pub args: Vec<String>,
}

impl Pager {
    /// Whether this is `less`, which is known to pass clickable links through
    pub fn is_less(&self) -> bool {
        stem(&self.program) == "less"
    }
}

fn stem(program: &str) -> String {
    Path::new(program)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// The pager the environment asks for; `None` if it asks for none
pub fn from_env() -> Result<Option<Pager>, shell_words::ParseError> {
    let variable = |name| env::var_os(name).map(|value| value.to_string_lossy().into_owned());
    choose(
        variable("ASCIIDOCR_PAGER").as_deref(),
        variable("PAGER").as_deref(),
        cfg!(windows),
    )
}

/// `ASCIIDOCR_PAGER` is used exactly as written. Otherwise it is `PAGER`, or `less`, and `less`
/// gets the options it needs to show our output (whatever `PAGER` gave it). `more` and `most`
/// don't show styles, so `less` takes their place
fn choose(
    ours: Option<&str>,
    general: Option<&str>,
    windows: bool,
) -> Result<Option<Pager>, shell_words::ParseError> {
    let split = |command: &str| -> Result<Option<Pager>, shell_words::ParseError> {
        // a Windows path's backslashes aren't escapes
        let command = if windows {
            command.replace('\\', "\\\\")
        } else {
            command.to_string()
        };
        let mut words = shell_words::split(&command)?.into_iter();
        Ok(words.next().map(|program| Pager {
            program,
            args: words.collect(),
        }))
    };
    if let Some(command) = ours {
        return split(command);
    }
    let Some(mut pager) = split(general.unwrap_or("less"))? else {
        return Ok(None);
    };
    if matches!(stem(&pager.program).as_str(), "more" | "most") {
        pager.program = "less".to_string();
        pager.args.clear();
    }
    if pager.is_less() {
        // styles, don't page what fits the screen, and leave on Ctrl-C
        pager.args = ["-R", "-F", "-K"].map(String::from).to_vec();
    }
    Ok(Some(pager))
}

/// Starts the pager, to be given its text by [`show`]
pub fn start(pager: &Pager) -> io::Result<Child> {
    Command::new(&pager.program)
        .args(&pager.args)
        .env("LESSCHARSET", "utf-8")
        .stdin(Stdio::piped())
        .spawn()
}

/// Gives the pager its text and waits until the person is done reading
pub fn show(mut child: Child, text: &str) -> io::Result<()> {
    let written = match child.stdin.take() {
        // (dropped at the end of this arm, so the pager sees the end of the text)
        Some(mut stdin) => stdin.write_all(text.as_bytes()),
        None => Ok(()),
    };
    child.wait()?;
    ignore_broken_pipe(written)
}

/// A reader that stops early (`q` in a pager, or `| head`) is no error
pub fn ignore_broken_pipe(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pager(program: &str, args: &[&str]) -> Option<Pager> {
        Some(Pager {
            program: program.to_string(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
        })
    }

    #[test]
    fn less_is_the_default() {
        assert_eq!(
            choose(None, None, false),
            Ok(pager("less", &["-R", "-F", "-K"]))
        );
    }

    #[test]
    fn less_from_pager_gets_our_options() {
        assert_eq!(
            choose(None, Some("/usr/bin/less -S"), false),
            Ok(pager("/usr/bin/less", &["-R", "-F", "-K"]))
        );
    }

    #[test]
    fn more_and_most_are_replaced() {
        for command in ["more", "/bin/most -w"] {
            assert_eq!(
                choose(None, Some(command), false),
                Ok(pager("less", &["-R", "-F", "-K"]))
            );
        }
    }

    #[test]
    fn our_variable_is_used_as_written() {
        assert_eq!(
            choose(Some("less -S 'a b'"), Some("cat"), false),
            Ok(pager("less", &["-S", "a b"]))
        );
        assert_eq!(choose(Some("more"), None, false), Ok(pager("more", &[])));
    }

    #[test]
    fn an_empty_variable_means_no_pager() {
        assert_eq!(choose(Some(""), Some("less"), false), Ok(None));
        assert_eq!(choose(None, Some(""), false), Ok(None));
    }

    #[test]
    fn a_windows_path_keeps_its_backslashes() {
        assert_eq!(
            choose(Some(r"C:\tools\less.exe -R"), None, true),
            Ok(pager(r"C:\tools\less.exe", &["-R"]))
        );
    }

    #[test]
    fn an_unclosed_quote_is_an_error() {
        assert!(choose(None, Some("less '"), false).is_err());
    }
}
