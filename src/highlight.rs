use std::sync::LazyLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::SyntaxSet;
use syntect::util::as_24_bit_terminal_escaped;

const THEME: &str = "base16-ocean.dark";
const RESET: &str = "\x1b[0m";

// Loading the grammars takes a moment: only pay for it once, on the first
// code block that needs them.
static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEME_SET: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

/// Load the grammars in the background, so the first preview does not wait.
pub fn preload() {
    std::thread::spawn(|| {
        LazyLock::force(&SYNTAXES);
        LazyLock::force(&THEME_SET);
    });
}

/// Color the lines of a code block written in `lang`. Each colored line ends
/// with a reset, so a line cut short never leaks its color. Lines come back
/// untouched when the language is unknown.
pub fn highlight(lines: &[String], lang: &str) -> Vec<String> {
    // mask runs `batch` blocks with cmd.exe; syntect only knows the extensions.
    let token = if lang == "batch" { "bat" } else { lang };
    let Some(syntax) = SYNTAXES.find_syntax_by_token(token) else {
        return lines.to_vec();
    };
    let theme: &Theme = &THEME_SET.themes[THEME];
    let mut highlighter = HighlightLines::new(syntax, theme);
    lines
        .iter()
        .map(|line| {
            // The grammars are the newline flavour: feed them whole lines.
            match highlighter.highlight_line(&format!("{line}\n"), &SYNTAXES) {
                Ok(ranges) => {
                    let colored = as_24_bit_terminal_escaped(&ranges, false);
                    format!("{}{RESET}", colored.trim_end_matches('\n'))
                }
                Err(_) => line.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::highlight;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
    }

    #[test]
    fn mask_languages_are_known() {
        for lang in ["sh", "bash", "zsh", "js", "javascript", "py", "python", "lua", "rb", "ruby", "php", "cmd", "batch"] {
            let out = highlight(&lines("x"), lang);
            assert!(out[0].contains("\x1b[38;2;"), "{lang} is not highlighted");
        }
    }

    #[test]
    fn unknown_language_is_returned_as_is() {
        assert_eq!(highlight(&lines("a\nb"), "nope"), lines("a\nb"));
    }

    #[test]
    fn every_colored_line_ends_with_a_reset() {
        for line in highlight(&lines("echo \"a\"\necho b"), "sh") {
            assert!(line.ends_with("\x1b[0m"), "{line:?}");
        }
    }
}
