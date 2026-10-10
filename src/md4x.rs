use crate::highlight::highlight;
use dialoguer::console::{measure_text_width, truncate_str};
use serde::Deserialize;
use std::ffi::c_void;
use std::os::raw::{c_char, c_uint, c_int};

// Renderer flags from md4x-ansi.h
const MD_ANSI_FLAG_DEBUG: c_uint = 0x0001;
const MD_ANSI_FLAG_SKIP_UTF8_BOM: c_uint = 0x0002;
const MD_ANSI_FLAG_CODE_META: c_uint = 0x0008;

// How md4x-ansi.c dims a code block.
const DIM: &str = "\x1b[2m";
const DIM_OFF: &str = "\x1b[22m";

const TAB_WIDTH: usize = 4;

// MD_DIALECT_ALL from md4x.h
const MD_DIALECT_ALL: c_uint =
    0x0004  // MD_FLAG_PERMISSIVEURLAUTOLINKS
    | 0x0008  // MD_FLAG_PERMISSIVEEMAILAUTOLINKS
    | 0x0400  // MD_FLAG_PERMISSIVEWWWAUTOLINKS
    | 0x0100  // MD_FLAG_TABLES
    | 0x0200  // MD_FLAG_STRIKETHROUGH
    | 0x0800  // MD_FLAG_TASKLISTS
    | 0x1000  // MD_FLAG_LATEXMATHSPANS
    | 0x2000  // MD_FLAG_WIKILINKS
    | 0x4000  // MD_FLAG_UNDERLINE
    | 0x10000 // MD_FLAG_FRONTMATTER
    | 0x20000 // MD_FLAG_COMPONENTS
    | 0x40000 // MD_FLAG_ATTRIBUTES
    | 0x80000; // MD_FLAG_ALERTS

extern "C" {
    fn md_ansi(
        input: *const c_char,
        input_size: c_uint,
        process_output: extern "C" fn(*const c_char, c_uint, *mut c_void),
        userdata: *mut c_void,
        parser_flags: c_uint,
        renderer_flags: c_uint,
    ) -> c_int;
}

extern "C" fn collect_output(text: *const c_char, size: c_uint, userdata: *mut c_void) {
    let buf = unsafe { &mut *(userdata as *mut Vec<u8>) };
    let slice = unsafe { std::slice::from_raw_parts(text as *const u8, size as usize) };
    buf.extend_from_slice(slice);
}

/// Where md4x rendered a code block, as reported with `MD_ANSI_FLAG_CODE_META`.
#[derive(Deserialize)]
struct CodeBlock {
    /// Byte range of the block in the rendered output.
    #[serde(rename = "s")]
    start: usize,
    #[serde(rename = "e")]
    end: usize,
    /// Language of the fence, empty when it has none.
    #[serde(rename = "l", default)]
    lang: String,
    /// What md4x writes in front of each code line: the enclosing indent
    /// (quote bars, list depth) followed by two spaces.
    #[serde(rename = "i", default)]
    prefix: String,
}

/// Render markdown to ANSI-colored terminal output, with code blocks framed
/// and labelled with their language. `width` is the room available in
/// columns; code lines that would overflow it are truncated so the frame
/// survives a wrapping preview pane. `0` means unlimited.
pub fn render_ansi(markdown: &str, width: usize) -> String {
    let mut output: Vec<u8> = Vec::with_capacity(markdown.len() * 2);
    let userdata = &mut output as *mut Vec<u8> as *mut c_void;

    let result = unsafe {
        md_ansi(
            markdown.as_ptr() as *const c_char,
            markdown.len() as c_uint,
            collect_output,
            userdata,
            MD_DIALECT_ALL,
            MD_ANSI_FLAG_DEBUG | MD_ANSI_FLAG_SKIP_UTF8_BOM | MD_ANSI_FLAG_CODE_META,
        )
    };

    if result != 0 {
        return markdown.to_string(); // fallback to raw markdown
    }

    // md4x appends the code block metadata, as JSON, after a NUL byte.
    let (body, meta) = match output.iter().position(|&b| b == 0) {
        Some(nul) => (&output[..nul], &output[nul + 1..]),
        None => (&output[..], &[][..]),
    };
    let blocks: Vec<CodeBlock> = serde_json::from_slice(meta).unwrap_or_default();

    cleanup_ansi(&frame_code_blocks(body, &blocks, width))
}

/// Replace every code block of `body` with its framed version.
fn frame_code_blocks(body: &[u8], blocks: &[CodeBlock], width: usize) -> String {
    let mut out = String::with_capacity(body.len() + blocks.len() * 64);
    let mut cursor = 0;
    for block in blocks {
        // The offsets come from C: leave a block as is rather than slice blindly.
        if block.start < cursor || block.end < block.start || block.end > body.len() {
            continue;
        }
        out.push_str(&String::from_utf8_lossy(&body[cursor..block.start]));
        out.push_str(&frame(&String::from_utf8_lossy(&body[block.start..block.end]), block, width));
        cursor = block.end;
    }
    out.push_str(&String::from_utf8_lossy(&body[cursor..]));
    out
}

/// Draw a code block, as md4x rendered it, inside a box whose top border
/// carries the language:
///
/// ```text
/// ┌ bash ─────────┐
/// │ source env.sh │
/// └───────────────┘
/// ```
fn frame(region: &str, block: &CodeBlock, width: usize) -> String {
    let code = region.strip_prefix(DIM).unwrap_or(region);
    let code = code.strip_suffix(DIM_OFF).unwrap_or(code);
    let lines: Vec<String> = code
        .lines()
        .map(|line| expand_tabs(line.strip_prefix(block.prefix.as_str()).unwrap_or(line)))
        .collect();

    // The frame takes the place of the two spaces md4x indents code with.
    let indent = block.prefix.strip_suffix("  ").unwrap_or(&block.prefix);

    let longest = lines
        .iter()
        .map(|line| measure_text_width(line))
        .chain(std::iter::once(measure_text_width(&block.lang)))
        .max()
        .unwrap_or(0);
    // A framed line is the indent, then `│ `, the code and ` │`.
    let inner = if width == 0 {
        longest
    } else {
        longest.min(width.saturating_sub(measure_text_width(indent) + 4).max(1))
    };

    let mut out = String::new();
    if block.lang.is_empty() {
        out.push_str(&format!("{indent}{DIM}┌{}┐{DIM_OFF}\n", "─".repeat(inner + 2)));
    } else {
        let label = fit(&block.lang, inner);
        let rule = "─".repeat(inner - measure_text_width(&label));
        out.push_str(&format!("{indent}{DIM}┌ {label} {rule}┐{DIM_OFF}\n"));
    }
    for line in &highlight(&lines, &block.lang) {
        let text = fit(line, inner);
        let pad = " ".repeat(inner - measure_text_width(&text));
        out.push_str(&format!("{indent}{DIM}│{DIM_OFF} {text}{pad} {DIM}│{DIM_OFF}\n"));
    }
    out.push_str(&format!("{indent}{DIM}└{}┘{DIM_OFF}\n", "─".repeat(inner + 2)));
    out
}

/// Cut `text` to `width` columns, ending with `…` when something was dropped.
/// `truncate_str` alone also cuts text that fits exactly, as it always keeps
/// room for the tail.
fn fit(text: &str, width: usize) -> std::borrow::Cow<'_, str> {
    if measure_text_width(text) <= width {
        std::borrow::Cow::Borrowed(text)
    } else {
        truncate_str(text, width, "…")
    }
}

/// Replace tabs with spaces up to the next tab stop: a tab has no width of its
/// own, and the right border must line up.
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = TAB_WIDTH - column % TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', spaces));
            column += spaces;
        } else {
            out.push(ch);
            column += measure_text_width(ch.encode_utf8(&mut [0; 4]));
        }
    }
    out
}

/// Clean up ANSI codes for skim preview compatibility:
/// - Remove OSC sequences (hyperlinks)
/// - Remove dim/dim-reset
/// - Remove background colors
/// - Replace style-off codes (\x1b[22m, \x1b[24m, etc.) with full reset \x1b[0m
///   because skim only understands \x1b[0m for turning off styles
fn cleanup_ansi(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_dim = false;

    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            // OSC sequence (md4x's OSC 8 hyperlinks): skim cannot show them and
            // prints stray characters instead, so drop the sequence up to its
            // terminator, BEL or ESC \, and keep the text around it.
            if let Some(&']') = chars.peek() {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
                continue;
            }
            // Collect the full escape sequence
            let mut seq = String::from(ch);
            if let Some(&'[') = chars.peek() {
                seq.push(chars.next().unwrap());
                while let Some(&c) = chars.peek() {
                    seq.push(chars.next().unwrap());
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }

            // Dim on → replace with muted gray
            if seq == "\x1b[2m" {
                in_dim = true;
                result.push_str("\x1b[38;5;245m"); // gray
                continue;
            }
            // \x1b[22m = bold off AND dim off
            if seq == "\x1b[22m" {
                if in_dim {
                    in_dim = false;
                    result.push_str("\x1b[0m"); // reset gray
                    continue;
                }
                // Was closing bold → use full reset
                result.push_str("\x1b[0m");
                continue;
            }
            // Skip background colors \x1b[40m..\x1b[47m
            if seq.starts_with("\x1b[4") && seq.len() == 5 && seq.ends_with('m') {
                let digit = seq.chars().nth(3).unwrap_or('0');
                if digit >= '0' && digit <= '7' {
                    continue;
                }
            }
            // Skip extended background colors
            if seq.starts_with("\x1b[48;") {
                continue;
            }
            // Replace style-off codes with full reset
            // \x1b[24m = underline off, \x1b[23m = italic off, \x1b[29m = strikethrough off
            if seq == "\x1b[24m" || seq == "\x1b[23m" || seq == "\x1b[29m" {
                result.push_str("\x1b[0m");
                continue;
            }
            result.push_str(&seq);
        } else {
            result.push(ch);
        }
    }

    result
}


#[cfg(test)]
mod tests {
    /// Drop the escape sequences so assertions read like the terminal output.
    fn plain(markdown: &str) -> String {
        plain_at(markdown, 0)
    }

    /// Same as `plain`, rendered for a preview `width` columns wide.
    fn plain_at(markdown: &str, width: usize) -> String {
        let rendered = super::render_ansi(markdown, width);
        let mut out = String::with_capacity(rendered.len());
        let mut chars = rendered.chars();
        while let Some(ch) = chars.next() {
            if ch != '\x1b' {
                out.push(ch);
                continue;
            }
            for esc in chars.by_ref() {
                if esc.is_ascii_alphabetic() {
                    break;
                }
            }
        }
        out
    }

    // Guards the md4x patch applied by build.rs: without it, the first item of
    // a list nested in a *tight* list item lands on the parent's line — which
    // is exactly how mask's `**OPTIONS**` blocks are written.
    #[test]
    fn nested_list_in_tight_item_starts_on_its_own_line() {
        assert_eq!(
            plain("- release\n  - flags: -r\n  - type: boolean\n"),
            "* release\n  * flags: -r\n  * type: boolean\n\n"
        );
    }

    #[test]
    fn nested_list_in_loose_item_is_unchanged() {
        assert_eq!(
            plain("- release\n  - flags: -r\n\n- jobs\n  - type: string\n"),
            "* release\n  * flags: -r\n\n* jobs\n  * type: string\n\n"
        );
    }

    #[test]
    fn flat_list_is_unchanged() {
        assert_eq!(plain("- a\n- b\n"), "* a\n* b\n");
    }

    #[test]
    fn code_block_is_framed_with_its_language() {
        assert_eq!(
            plain("```bash\necho hi\n```\n"),
            "┌ bash ───┐\n\
             │ echo hi │\n\
             └─────────┘\n"
        );
    }

    #[test]
    fn code_block_without_language_has_a_plain_top_border() {
        assert_eq!(plain("```\nls\n```\n"), "┌────┐\n│ ls │\n└────┘\n");
    }

    #[test]
    fn code_lines_are_padded_to_the_longest_one() {
        assert_eq!(
            plain("```sh\na\nlonger\n```\n"),
            "┌ sh ────┐\n\
             │ a      │\n\
             │ longer │\n\
             └────────┘\n"
        );
    }

    #[test]
    fn tabs_are_expanded_so_the_right_border_lines_up() {
        assert_eq!(
            plain("```make\n\tbuild\n```\n"),
            "┌ make ─────┐\n\
             │     build │\n\
             └───────────┘\n"
        );
    }

    // skim wraps preview lines, so a line wider than the pane would break the
    // frame: truncate it and keep the right border.
    #[test]
    fn long_code_lines_are_truncated_to_the_preview_width() {
        assert_eq!(
            plain_at("```sh\necho hello world\n```\n", 12),
            "┌ sh ──────┐\n\
             │ echo he… │\n\
             └──────────┘\n"
        );
    }

    #[test]
    fn a_language_wider_than_the_frame_is_truncated() {
        assert_eq!(
            plain_at("```typescript\nx\n```\n", 9),
            "┌ type… ┐\n\
             │ x     │\n\
             └───────┘\n"
        );
    }

    // Guards the md4x patch applied by build.rs: md4x used to count the
    // captured indent prefix as emitted output, shifting every following code
    // block offset by two bytes.
    #[test]
    fn every_code_block_is_framed_when_there_are_several() {
        assert_eq!(
            plain("```sh\na\n```\n\ntext\n\n```sh\nb\n```\n"),
            "┌ sh ┐\n│ a  │\n└────┘\n\
             \n\
             text\n\
             \n\
             ┌ sh ┐\n│ b  │\n└────┘\n"
        );
    }

    #[test]
    fn a_code_block_in_a_list_item_keeps_the_list_indent() {
        let out = plain("- item\n\n  ```sh\n  ls\n  ```\n");
        assert!(out.contains("  ┌ sh ┐\n  │ ls │\n  └────┘\n"), "got:\n{out}");
    }

    #[test]
    fn code_in_a_known_language_is_highlighted() {
        let out = super::render_ansi("```bash\necho hi # greet\n```\n", 0);
        assert!(out.contains("\x1b[38;2;"), "no 24-bit color in:\n{out:?}");
    }

    #[test]
    fn code_in_an_unknown_language_is_left_uncolored() {
        let out = super::render_ansi("```nope\necho hi\n```\n", 0);
        assert!(!out.contains("\x1b[38;2;"), "unexpected color in:\n{out:?}");
    }

    // A truncated line drops its last tokens but must still turn the color off
    // before the padding and the right border.
    #[test]
    fn a_truncated_highlighted_line_resets_its_color() {
        let out = super::render_ansi("```sh\necho \"hello world\"\n```\n", 12);
        let line = out.lines().nth(1).unwrap();
        assert!(line.contains("\x1b[38;2;"), "no 24-bit color in:\n{line:?}");
        let cut = line.find('…').unwrap();
        let tail = &line[cut..cut + line[cut..].find('│').unwrap()];
        assert!(tail.contains("\x1b[0m"), "color leaks past the cut:\n{line:?}");
    }

    // md4x wraps links in OSC 8 hyperlink sequences, which skim prints as
    // stray characters: only the link text must remain.
    #[test]
    fn links_keep_their_text_without_hyperlink_sequences() {
        let out = super::render_ansi("See [the docs](https://example.com).\n", 0);
        assert!(!out.contains("\x1b]"), "OSC sequence left in:\n{out:?}");
        assert_eq!(plain("See [the docs](https://example.com).\n"), "See the docs.\n");
    }

    // The quote bar prefix carries escape codes of its own.
    #[test]
    fn a_code_block_in_a_quote_keeps_the_quote_bar() {
        assert_eq!(
            plain("> ```sh\n> ls\n> ```\n"),
            "  │ ┌ sh ┐\n  │ │ ls │\n  │ └────┘\n"
        );
    }
}
