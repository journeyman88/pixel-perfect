// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The pixel-perfect Authors

//! The agent skill of `skills/pixel-perfect/` stays true to this build: its
//! command lines parse with the CLI, its worksheets validate (or fail with the
//! code they claim), its codes exist with their current domain and title, and
//! the binary embeds exactly the files of the directory.

use std::path::{Path, PathBuf};

use clap::Parser;
use pixel_perfect::{Code, Format, Level, LoadError};
use regex::Regex;

// Two files of the binary, compiled into this test too (see their header
// comments): the command line, and the embedded skill.
#[path = "../src/cli/args.rs"]
#[allow(dead_code)]
mod args;
#[path = "../src/cli/skill.rs"]
#[allow(dead_code)]
mod skill;

fn skill_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("skills/pixel-perfect")
}

/// The Markdown files of the skill, by path relative to its directory, with
/// `/` as separator, sorted.
fn skill_files() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, out);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                let name = relative
                    .components()
                    .map(|c| c.as_os_str().to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(&skill_dir(), &skill_dir(), &mut files);
    files.sort();
    files
}

// The checker. Every check takes the name of a file and its text, and
// returns the problems found as `file:line: ...`, so that the self-test can
// run it on fixtures.

/// What the line before a fenced block says about it.
#[derive(Debug, PartialEq)]
enum Marker {
    None,
    /// `<!-- fragment -->`: part of a worksheet, not validated.
    Fragment,
    /// `<!-- invalid: PP-xxxxxx -->`: must fail with this code.
    Invalid(String),
}

#[derive(Debug)]
struct Block {
    tag: String,
    /// 1-based line of the first line inside the block.
    line: usize,
    text: String,
    marker: Marker,
}

/// The fenced code blocks of a Markdown text (```` ```tag ```` to ```` ``` ````).
fn blocks(text: &str) -> Vec<Block> {
    let invalid = Regex::new(r"^<!--\s*invalid:\s*(\S+)\s*-->$").unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        let Some(tag) = trimmed.strip_prefix("```") else {
            i += 1;
            continue;
        };
        let indent = lines[i].len() - trimmed.len();
        let before = if i > 0 { lines[i - 1].trim() } else { "" };
        let marker = if before == "<!-- fragment -->" {
            Marker::Fragment
        } else if let Some(c) = invalid.captures(before) {
            Marker::Invalid(c[1].to_owned())
        } else {
            Marker::None
        };
        let start = i + 1;
        let mut end = start;
        while end < lines.len() && lines[end].trim() != "```" {
            end += 1;
        }
        let body: Vec<&str> = lines[start..end]
            .iter()
            .map(|l| {
                l.get(indent..)
                    .filter(|_| l.len() >= indent)
                    .unwrap_or(l.trim_start())
            })
            .collect();
        blocks.push(Block {
            tag: tag.trim().to_owned(),
            line: start + 1,
            text: body.join("\n") + "\n",
            marker,
        });
        i = end + 1;
    }
    blocks
}

/// Splits a shell command line into words: whitespace separates words,
/// single and double quotes group, a backslash escapes the next character.
/// Stops at an unquoted comment, pipe, list operator or redirection, since
/// what follows is not part of the command.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    word.push(q);
                }
            }
            '"' => {
                in_word = true;
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' => word.extend(chars.next()),
                        _ => word.push(q),
                    }
                }
            }
            '\\' => {
                in_word = true;
                word.extend(chars.next());
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '#' if !in_word => break,
            '|' | '&' | ';' | '>' | '<' if !in_word => break,
            '>' | '<' if word == "2" || word == "1" => {
                word.clear();
                in_word = false;
                break;
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
}

/// Every `pixel-perfect` line of the `sh` blocks parses with the CLI.
fn check_commands(file: &str, text: &str) -> Vec<String> {
    use clap::error::ErrorKind;
    let mut problems = Vec::new();
    for block in blocks(text).into_iter().filter(|b| b.tag == "sh") {
        // Join backslash continuations, remembering where each command starts.
        let mut commands: Vec<(usize, String)> = Vec::new();
        let mut pending: Option<(usize, String)> = None;
        for (n, raw) in block.text.lines().enumerate() {
            let line = block.line + n;
            let (start, mut joined) = pending.take().unwrap_or((line, String::new()));
            match raw.trim_end().strip_suffix('\\') {
                Some(head) => {
                    joined.push_str(head);
                    joined.push(' ');
                    pending = Some((start, joined));
                }
                None => {
                    joined.push_str(raw);
                    commands.push((start, joined));
                }
            }
        }
        commands.extend(pending);
        for (line, command) in commands {
            let words = shell_words(command.trim());
            if words.first().map(String::as_str) != Some("pixel-perfect") {
                continue;
            }
            if let Err(e) = args::Cli::try_parse_from(&words)
                && !matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion)
            {
                let error = e.render().to_string();
                problems.push(format!(
                    "{file}:{line}: `{}` does not parse: {}",
                    command.trim(),
                    error.lines().next().unwrap_or_default()
                ));
            }
        }
    }
    problems
}

/// Every whole worksheet validates, or fails with the code of its marker.
fn check_worksheets(file: &str, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for block in blocks(text) {
        let format = match block.tag.as_str() {
            "yaml" | "yml" => Format::Yaml,
            "json" => Format::Json,
            "toml" => Format::Toml,
            _ => continue,
        };
        let line = block.line;
        let result = pixel_perfect::load_str(&block.text, format);
        let diagnostics = |e: &LoadError| match e {
            LoadError::Invalid { diagnostics } => diagnostics
                .iter()
                .map(|d| format!("\n    {} {d}", d.code.code()))
                .collect::<String>(),
            e => format!("\n    {e}"),
        };
        match (&block.marker, result) {
            (Marker::Fragment, _) => {}
            (Marker::None, Ok(_)) => {}
            (Marker::None, Err(e)) => problems.push(format!(
                "{file}:{line}: worksheet does not validate:{}",
                diagnostics(&e)
            )),
            (Marker::Invalid(code), Ok(_)) => problems.push(format!(
                "{file}:{line}: worksheet marked invalid ({code}) validates"
            )),
            (Marker::Invalid(code), Err(e)) => {
                let found = match &e {
                    LoadError::Invalid { diagnostics } => {
                        diagnostics.iter().any(|d| d.code.code() == code)
                    }
                    e => e.code().code() == code,
                };
                if !found {
                    problems.push(format!(
                        "{file}:{line}: worksheet marked invalid ({code}) fails with other codes:{}",
                        diagnostics(&e)
                    ));
                }
            }
        }
    }
    problems
}

/// Every code exists, with the `domain/title` written next to it.
fn check_codes(file: &str, text: &str) -> Vec<String> {
    let code = Regex::new(r"PP-[0-9A-F]{6}").unwrap();
    let token = Regex::new(r"`([^`]+)`").unwrap();
    let name = Regex::new(r"^[a-z][a-z0-9-]*/[a-z][a-z0-9-]*$").unwrap();
    let mut problems = Vec::new();
    for (n, line) in text.lines().enumerate() {
        for m in code.find_iter(line) {
            let Some(known) = Code::ALL.iter().find(|c| c.code() == m.as_str()) else {
                problems.push(format!("{file}:{}: unknown code {}", n + 1, m.as_str()));
                continue;
            };
            // The first backquoted token after the code, if it looks like
            // `domain/title`, names the code.
            let rest = &line[m.end()..];
            let rest = rest.strip_prefix('`').unwrap_or(rest);
            if let Some(t) = token.captures(rest).map(|c| c[1].to_owned())
                && name.is_match(&t)
            {
                let expected = format!("{}/{}", known.domain(), known.title());
                if t != expected {
                    problems.push(format!(
                        "{file}:{}: {} is `{expected}`, not `{t}`",
                        n + 1,
                        m.as_str()
                    ));
                }
            }
        }
    }
    problems
}

/// Every relative link names a file of the skill directory.
fn check_links(file: &str, text: &str, exists: &dyn Fn(&str) -> bool) -> Vec<String> {
    let link = Regex::new(r"\]\(([^)\s]+)\)").unwrap();
    let dir = match file.rfind('/') {
        Some(i) => &file[..=i],
        None => "",
    };
    let mut problems = Vec::new();
    for (n, line) in text.lines().enumerate() {
        for c in link.captures_iter(line) {
            let target = &c[1];
            if target.contains("://") || target.starts_with('#') || target.starts_with("mailto:") {
                continue;
            }
            let path = target.split('#').next().unwrap();
            // Resolve `..` and `.` against the directory of the file.
            let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
            let mut outside = false;
            for part in path.split('/') {
                match part {
                    "." | "" => {}
                    ".." => outside |= parts.pop().is_none(),
                    p => parts.push(p),
                }
            }
            let resolved = parts.join("/");
            if outside || !exists(&resolved) {
                problems.push(format!(
                    "{file}:{}: link `{target}` names no file of the skill",
                    n + 1
                ));
            }
        }
    }
    problems
}

/// Runs every check on a set of skill files.
fn check_all(files: &[(String, String)]) -> Vec<String> {
    let exists = |p: &str| files.iter().any(|(name, _)| name == p);
    let mut problems = Vec::new();
    for (name, text) in files {
        problems.extend(check_commands(name, text));
        problems.extend(check_worksheets(name, text));
        problems.extend(check_codes(name, text));
        problems.extend(check_links(name, text, &exists));
    }
    problems
}

fn assert_no_problems(problems: &[String]) {
    assert!(
        problems.is_empty(),
        "{} problem(s) in the skill:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The YAML front matter of `SKILL.md` and the line count of its body.
fn front_matter(text: &str) -> (serde_json::Value, usize) {
    let body = text
        .strip_prefix("---\n")
        .expect("SKILL.md starts with ---");
    let end = body.find("\n---\n").expect("front matter ends with ---");
    let front = serde_norway::from_str(&body[..end + 1]).expect("front matter is YAML");
    (front, body[end + 5..].lines().count())
}

// The checks on the skill.

#[test]
fn front_matter_and_size() {
    let text = std::fs::read_to_string(skill_dir().join("SKILL.md")).unwrap();
    let (front, body_lines) = front_matter(&text);
    assert_eq!(front["name"], "pixel-perfect");
    let description = front["description"].as_str().expect("a description");
    assert!(!description.trim().is_empty());
    assert!(
        description.chars().count() <= 1024,
        "description is {} characters",
        description.chars().count()
    );
    // The version is added when printing, never written in the source.
    assert!(front.get("metadata").is_none());
    assert!(body_lines <= 500, "body is {body_lines} lines");
}

#[test]
fn links_resolve() {
    let files = skill_files();
    let exists = |p: &str| files.iter().any(|(name, _)| name == p);
    let problems: Vec<String> = files
        .iter()
        .flat_map(|(name, text)| check_links(name, text, &exists))
        .collect();
    assert_no_problems(&problems);
}

#[test]
fn commands_parse() {
    let problems: Vec<String> = skill_files()
        .iter()
        .flat_map(|(name, text)| check_commands(name, text))
        .collect();
    assert_no_problems(&problems);
}

#[test]
fn worksheets_validate() {
    let files = skill_files();
    let problems: Vec<String> = files
        .iter()
        .flat_map(|(name, text)| check_worksheets(name, text))
        .collect();
    assert_no_problems(&problems);
    // The checks ran on something: the format reference is made of worksheets.
    let format = &files
        .iter()
        .find(|(n, _)| n == "references/worksheet-format.md")
        .unwrap()
        .1;
    assert!(
        blocks(format)
            .iter()
            .filter(|b| b.tag == "yaml" && b.marker == Marker::None)
            .count()
            >= 8
    );
}

#[test]
fn codes_exist_with_their_names() {
    let problems: Vec<String> = skill_files()
        .iter()
        .flat_map(|(name, text)| check_codes(name, text))
        .collect();
    assert_no_problems(&problems);
}

#[test]
fn every_worksheet_and_render_error_is_explained() {
    const DOMAINS: &[&str] = &[
        "syntax",
        "conversion",
        "schema",
        "id",
        "reference",
        "inheritance",
        "palette",
        "sprite",
        "timeline",
        "time",
        "transform",
        "export",
        "render",
        "animation",
    ];
    let text = std::fs::read_to_string(skill_dir().join("references/diagnostics.md")).unwrap();
    let missing: Vec<&str> = Code::ALL
        .iter()
        .filter(|c| c.level() == Level::Error && DOMAINS.contains(&c.domain()))
        .map(|c| c.code())
        .filter(|code| !text.contains(&format!("`{code}`")))
        .collect();
    assert!(
        missing.is_empty(),
        "codes without an entry in references/diagnostics.md: {missing:?}"
    );
}

#[test]
fn invalid_snippets_cover_the_common_mistakes() {
    let text = std::fs::read_to_string(skill_dir().join("references/diagnostics.md")).unwrap();
    for code in ["PP-000011", "PP-000015"] {
        assert!(
            blocks(&text)
                .iter()
                .any(|b| b.marker == Marker::Invalid(code.to_owned())),
            "no snippet marked invalid with {code}"
        );
    }
}

fn recipes() -> String {
    std::fs::read_to_string(skill_dir().join("references/recipes.md")).unwrap()
}

#[test]
fn recipes_are_suggestions_before_the_first_recipe() {
    let text = recipes();
    let first_section = text.find("\n## ").expect("recipes have sections");
    assert!(
        text[..first_section].contains("suggestions, not limits"),
        "recipes.md must say its recipes are suggestions, not limits, before its first section"
    );
}

/// A flipbook whose frames are one sprite and sprites derived from it that
/// change only `_palette`, in at least two palettes.
fn has_palette_swap_flipbook(worksheet: &serde_json::Value) -> bool {
    let empty = Vec::new();
    let list = |key: &str| worksheet[key].as_array().unwrap_or(&empty);
    let sprite = |id: &str| list("sprites").iter().find(|s| s["id"] == id);
    // The base sprite and the palette of a sprite that only swaps palettes.
    let swap = |id: &str| -> Option<(String, String)> {
        let s = sprite(id)?;
        if s.get("overrideLines").is_some() {
            return None;
        }
        let palette = s["_palette"].as_str()?.to_owned();
        match s["_sprite"].as_str() {
            Some(base) => {
                let b = sprite(base)?;
                (b.get("_sprite").is_none() && b.get("lines").is_some())
                    .then(|| (base.to_owned(), palette))
            }
            None => s.get("lines").is_some().then(|| (id.to_owned(), palette)),
        }
    };
    list("flipbooks").iter().any(|f| {
        let frames: Option<Vec<(String, String)>> = f["frames"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .map(|frame| swap(frame["_sprite"].as_str()?))
            .collect();
        let Some(frames) = frames else { return false };
        let mut palettes: Vec<&str> = frames.iter().map(|(_, p)| p.as_str()).collect();
        palettes.sort();
        palettes.dedup();
        frames.len() >= 2
            && frames.iter().all(|(base, _)| *base == frames[0].0)
            && palettes.len() >= 2
    })
}

#[test]
fn recipes_show_a_gradual_color_change() {
    // Validation of these worksheets is checked by `worksheets_validate`.
    let found = blocks(&recipes())
        .iter()
        .filter(|b| b.tag == "yaml" && b.marker == Marker::None)
        .filter_map(|b| serde_norway::from_str::<serde_json::Value>(&b.text).ok())
        .any(|w| has_palette_swap_flipbook(&w));
    assert!(
        found,
        "recipes.md has no whole worksheet with a flipbook of palette swaps of one sprite"
    );
}

#[test]
fn palette_swap_flipbook_is_recognized() {
    let worksheet = |frames: &str| -> serde_json::Value {
        serde_norway::from_str(&format!(
            "sprites:\n\
             - {{ id: a, _palette: p, lines: [\"x\"] }}\n\
             - {{ id: b, _sprite: a, _palette: q }}\n\
             - {{ id: c, _sprite: a, _palette: q, overrideLines: {{ \"0\": \"x\" }} }}\n\
             - {{ id: d, _palette: q, lines: [\"x\"] }}\n\
             flipbooks:\n\
             - id: f\n  frames: [{frames}]\n"
        ))
        .unwrap()
    };
    let frame = |id: &str| format!("{{ _sprite: {id} }}");
    let frames = |ids: &[&str]| ids.iter().map(|i| frame(i)).collect::<Vec<_>>().join(", ");
    assert!(has_palette_swap_flipbook(&worksheet(&frames(&["a", "b"]))));
    // Rows changed, another base, or a single palette: not a palette swap.
    assert!(!has_palette_swap_flipbook(&worksheet(&frames(&["a", "c"]))));
    assert!(!has_palette_swap_flipbook(&worksheet(&frames(&["a", "d"]))));
    assert!(!has_palette_swap_flipbook(&worksheet(&frames(&["b", "b"]))));
}

#[test]
fn the_binary_embeds_exactly_the_skill_directory() {
    let on_disk = skill_files();
    let mut embedded: Vec<(String, String)> = skill::SOURCES
        .iter()
        .map(|&(p, t)| (p.to_owned(), t.to_owned()))
        .collect();
    embedded.sort();
    let names =
        |files: &[(String, String)]| files.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    assert_eq!(names(&embedded), names(&on_disk));
    assert_eq!(embedded, on_disk);
    assert_eq!(skill::SOURCES[0].0, "SKILL.md");
}

// The embedded skill. Kept here rather than in `src/cli/skill.rs`, which
// this file includes: tests there would run twice.

#[test]
fn version_goes_at_the_end_of_the_front_matter() {
    let text = "---\nname: x\ndescription: y\n---\n# Body\n";
    assert_eq!(
        skill::with_version(text, "1.2.3"),
        "---\nname: x\ndescription: y\nmetadata:\n  pixel-perfect-version: \"1.2.3\"\n---\n# Body\n"
    );
}

#[test]
fn text_without_front_matter_gets_one() {
    assert_eq!(
        skill::with_version("# Body\n", "1.2.3"),
        "---\nmetadata:\n  pixel-perfect-version: \"1.2.3\"\n---\n# Body\n"
    );
}

#[test]
fn installed_files_are_the_sources_and_the_schema() {
    let paths: Vec<_> = skill::files().into_iter().map(|(p, _)| p).collect();
    let mut expected: Vec<_> = skill::SOURCES.iter().map(|&(p, _)| p).collect();
    expected.push(skill::SCHEMA_PATH);
    assert_eq!(paths, expected);
}

// The checker finds what it is meant to find.

fn fixture(name: &str) -> (String, String) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skill")
        .join(name);
    (name.to_owned(), std::fs::read_to_string(path).unwrap())
}

#[test]
fn checker_reports_a_bad_command() {
    let (name, text) = fixture("bad-command.md");
    let problems = check_commands(&name, &text);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems[0].starts_with("bad-command.md:6: "),
        "{problems:#?}"
    );
    assert!(problems[0].contains("--scael"), "{problems:#?}");
    // A continued command is reported at its first line.
    assert!(
        problems[1].starts_with("bad-command.md:8: "),
        "{problems:#?}"
    );
}

#[test]
fn checker_reports_a_drifting_snippet() {
    let (name, text) = fixture("drifting-snippet.md");
    let problems = check_worksheets(&name, &text);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(
        problems[0].starts_with("drifting-snippet.md:6: "),
        "{problems:#?}"
    );
    // The diagnostics of the snippet are printed.
    assert!(problems[0].contains("PP-00000A"), "{problems:#?}");
}

#[test]
fn checker_reports_a_wrong_invalid_code() {
    let (name, text) = fixture("wrong-invalid-code.md");
    let problems = check_worksheets(&name, &text);
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(
        problems[0].contains("fails with other codes"),
        "{problems:#?}"
    );
    assert!(problems[0].contains("PP-000011"), "{problems:#?}");
    assert!(problems[1].contains("validates"), "{problems:#?}");
}

#[test]
fn checker_reports_wrong_codes_and_links() {
    let (name, text) = fixture("wrong-names.md");
    let problems = check_all(&[(name, text)]);
    assert_eq!(problems.len(), 3, "{problems:#?}");
    assert!(
        problems
            .iter()
            .any(|p| p.contains("unknown code PP-0FFFFF"))
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("PP-000011 is `sprite/row-width`, not `sprite/width`"))
    );
    assert!(problems.iter().any(|p| p.contains("link `missing.md`")));
}

#[test]
fn shell_words_split_like_a_shell() {
    assert_eq!(
        shell_words(r#"pixel-perfect render "my art.yaml" -o 'out dir' 2>log.ndjson"#),
        ["pixel-perfect", "render", "my art.yaml", "-o", "out dir"]
    );
    assert_eq!(
        shell_words("pixel-perfect validate a.yaml --log-format json | jq . # check"),
        [
            "pixel-perfect",
            "validate",
            "a.yaml",
            "--log-format",
            "json"
        ]
    );
    assert_eq!(shell_words(r"a\ b c#d"), ["a b", "c#d"]);
}
