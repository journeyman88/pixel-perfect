// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The confirmation of `pixel-perfect prune`.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

/// Why `prune` cannot ask for confirmation; `None` if it can. `json` is
/// whether standard error carries JSON messages.
pub fn cannot_ask(json: bool) -> Option<&'static str> {
    if json {
        Some("--log-format json leaves no room for a question")
    } else if test_terminal() {
        None
    } else if !io::stdin().is_terminal() {
        Some("standard input is not a terminal")
    } else if !io::stderr().is_terminal() {
        Some("standard error is not a terminal")
    } else {
        None
    }
}

/// In debug builds, `PIXEL_PERFECT_TEST_TERMINAL` makes `prune` ask even
/// without a terminal, so that tests can answer through a pipe.
fn test_terminal() -> bool {
    cfg!(debug_assertions) && std::env::var_os("PIXEL_PERFECT_TEST_TERMINAL").is_some()
}

/// Lists `files` on `output`, asks whether to delete them, and reads the
/// answer from `input`. Only `y` and `yes` confirm; if the question cannot
/// be shown or the answer cannot be read, the answer is no.
pub fn confirm(files: &[PathBuf], input: &mut impl BufRead, output: &mut impl Write) -> bool {
    ask(files, input, output).unwrap_or(false)
}

fn ask(files: &[PathBuf], input: &mut impl BufRead, output: &mut impl Write) -> io::Result<bool> {
    for file in files {
        writeln!(output, "{}", file.display())?;
    }
    let n = files.len();
    let noun = if n == 1 { "file" } else { "files" };
    write!(
        output,
        "delete {n} {noun} (and the directories left empty)? [y/N] "
    )?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let answer = answer.trim();
    Ok(answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(text: &[u8]) -> bool {
        confirm(&[PathBuf::from("out/a.png")], &mut &*text, &mut Vec::new())
    }

    #[test]
    fn only_y_and_yes_confirm() {
        for yes in ["y\n", "Y\n", "yes\n", " YES \r\n", "y"] {
            assert!(answer(yes.as_bytes()), "{yes:?}");
        }
        for no in ["n\n", "\n", "", "yep\n", "no\ny\n"] {
            assert!(!answer(no.as_bytes()), "{no:?}");
        }
        assert!(!answer(b"\xFF\n"), "not UTF-8");
    }

    #[test]
    fn lists_the_files_before_the_question() {
        let mut output = Vec::new();
        let files = [PathBuf::from("out/a.png"), PathBuf::from("out/b.png")];
        confirm(&files, &mut &b"n\n"[..], &mut output);
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "out/a.png\nout/b.png\ndelete 2 files (and the directories left empty)? [y/N] "
        );
        let mut output = Vec::new();
        confirm(&files[..1], &mut &b"n\n"[..], &mut output);
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "out/a.png\ndelete 1 file (and the directories left empty)? [y/N] "
        );
    }

    #[test]
    fn a_question_that_cannot_be_shown_is_declined() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let files = [PathBuf::from("out/a.png")];
        assert!(!confirm(&files, &mut &b"y\n"[..], &mut Closed));
    }
}
