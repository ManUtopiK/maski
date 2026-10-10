use colored::*;
use dialoguer::{Confirm, Input, Select};
use skim::prelude::*;
use std::collections::HashMap;
use std::process;
use std::sync::Arc;

use crate::banner::{self, Banner};
use crate::md4x;
use crate::types::Command;

struct ListItem {
    label: String,
    banner: Banner,
    /// The section without its description, which the banner shows.
    markdown: String,
    /// Preview width to assume until skim has drawn the pane once: before
    /// that, it reports a width of 0.
    fallback_width: usize,
}

impl SkimItem for ListItem {
    fn text(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.label)
    }

    // Rendered on demand rather than up front: code block frames are sized to
    // the pane, and md4x renders a task section in well under a millisecond.
    fn preview(&self, context: PreviewContext) -> ItemPreview {
        let width = if context.width > 0 { context.width } else { self.fallback_width };
        ItemPreview::AnsiText(render_preview(&self.banner, &self.markdown, width))
    }
}

/// Columns of blank space on the left of every preview line.
const PREVIEW_MARGIN: usize = 2;

fn render_preview(banner: &Banner, markdown: &str, width: usize) -> String {
    // skim wraps a line as soon as it reaches the last column, which would
    // break a frame drawn edge to edge: keep that column free.
    let room = width.saturating_sub(PREVIEW_MARGIN + 1).max(1);
    let rendered = format!("{}\n{}", banner.render(room), md4x::render_ansi(markdown, room));
    // Leading blank line so skim's preview scroll indicator (e.g. "1/13",
    // drawn top-right) does not overlap the first line of content.
    format!("\n{}", pad_lines(&rendered, PREVIEW_MARGIN))
}

/// Best guess at the preview pane width from the terminal size, minus the
/// column skim draws the pane border in.
fn fallback_preview_width(preview_pos: &str) -> usize {
    let (_rows, columns) = dialoguer::console::Term::stdout().size();
    let columns = columns as usize;
    let pane = match preview_pos {
        "left" | "right" => columns / 2,
        _ => columns,
    };
    pane.saturating_sub(1)
}

fn pad_lines(text: &str, margin: usize) -> String {
    let pad = " ".repeat(margin);
    text.lines()
        .map(|line| format!("{}{}", pad, line))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The description and the markdown shown in a command's preview: its
/// maskfile section, or a summary rebuilt from `mask --introspect` when the
/// section is not found.
fn preview_markdown(cmd: &Command, breadcrumb: &[String], sections: &HashMap<String, String>) -> (String, String) {
    // Build the lookup key matching maskfile_reader format
    let mut key_parts: Vec<&str> = breadcrumb.iter().map(|s| s.as_str()).collect();
    key_parts.push(&cmd.name);
    let key = key_parts.join(" > ");

    if let Some(section) = sections.get(&key) {
        banner::split_description(section)
    } else {
        // Fallback: build from introspect data. mask may have taken an alert
        // for the description (see `split_description`): drop it then.
        let description = if cmd.description.starts_with("[!") { String::new() } else { cmd.description.clone() };
        let md = match cmd.script {
            Some(ref script) => format!("```{}\n{}\n```\n", script.executor, script.source.trim_end()),
            None => String::new(),
        };
        (description, md)
    }
}

fn build_items(
    commands: &[Command],
    breadcrumb: &[String],
    preview_pos: &str,
    sections: &HashMap<String, String>,
) -> Vec<Arc<dyn SkimItem>> {
    let fallback_width = fallback_preview_width(preview_pos);
    commands
        .iter()
        .map(|cmd| {
            let label = if !cmd.subcommands.is_empty() {
                format!("{}  ▸", cmd.name)
            } else {
                cmd.name.clone()
            };
            let (description, markdown) = preview_markdown(cmd, breadcrumb, sections);
            Arc::new(ListItem {
                label,
                banner: Banner::new(cmd, breadcrumb, description),
                markdown,
                fallback_width,
            }) as Arc<dyn SkimItem>
        })
        .collect()
}

fn build_header(breadcrumb: &[String]) -> String {
    let nav_hint = "↑↓ navigate  → enter subcommands  ← back  Enter run  Esc quit";
    if breadcrumb.is_empty() {
        nav_hint.to_string()
    } else {
        format!("{}\n\n📂 {}", nav_hint, breadcrumb.join(" > "))
    }
}

/// How much of the screen the preview takes. Above or below the list, it gets
/// every row the list does not need, so a short list leaves no blank gap; a
/// long list still keeps half the screen. Beside the list, half the width.
fn preview_size(preview_pos: &str, rows: usize, items: usize, header_lines: usize) -> String {
    if !matches!(preview_pos, "up" | "down") || rows == 0 {
        return "50%".to_string();
    }
    // The list pane holds the items, the header, the match count and the prompt.
    let list = items + header_lines + 2;
    if list > rows / 2 {
        return "50%".to_string();
    }
    (rows - list).to_string()
}

fn run_skim(commands: &[Command], breadcrumb: &[String], preview_pos: &str, sections: &HashMap<String, String>) -> Option<(usize, Key)> {
    let items = build_items(commands, breadcrumb, preview_pos, sections);
    let header = build_header(breadcrumb);
    let (rows, _columns) = dialoguer::console::Term::stdout().size();
    let size = preview_size(preview_pos, rows as usize, items.len(), header.lines().count());
    let preview_window = format!("{}:{}:wrap", preview_pos, size);

    let options = SkimOptionsBuilder::default()
        .height(Some("100%"))
        .preview(Some(""))
        .preview_window(Some(&preview_window))
        .multi(false)
        .expect(Some("right,left,enter".to_string()))
        .prompt(Some("  Command> "))
        .header(Some(&header))
        .build()
        .expect("failed to build skim options");

    let (tx, rx): (SkimItemSender, SkimItemReceiver) = unbounded();
    for item in items {
        tx.send(item).unwrap();
    }
    drop(tx);

    let output = Skim::run_with(&options, Some(rx));

    match output {
        Some(out) if !out.is_abort && !out.selected_items.is_empty() => {
            let selected_text = out.selected_items[0].output().to_string();
            let index = commands.iter().enumerate().find_map(|(i, cmd)| {
                let label = if !cmd.subcommands.is_empty() {
                    format!("{}  ▸", cmd.name)
                } else {
                    cmd.name.clone()
                };
                if label == selected_text.trim_end() {
                    Some(i)
                } else {
                    None
                }
            });

            index.map(|i| (i, out.final_key))
        }
        _ => None,
    }
}

/// Prompt for arguments and flags, returns (positional_args, flag_args) for the mask command line.
fn prompt_arguments(cmd: &Command) -> (Vec<String>, Vec<String>) {
    let mut positional = Vec::new();
    let mut flags = Vec::new();

    // Required args
    for arg in &cmd.required_args {
        let val: String = Input::new()
            .with_prompt(&arg.name)
            .interact_text()
            .unwrap_or_else(|_| process::exit(0));
        positional.push(val);
    }

    // Optional args
    for arg in &cmd.optional_args {
        let val: String = Input::new()
            .with_prompt(format!("{} (optional)", arg.name))
            .allow_empty(true)
            .interact_text()
            .unwrap_or_else(|_| process::exit(0));
        if !val.is_empty() {
            positional.push(val);
        }
    }

    // Named flags
    for flag in &cmd.named_flags {
        if flag.name == "verbose" {
            continue;
        }

        if !flag.choices.is_empty() {
            let selection = Select::new()
                .with_prompt(&flag.name)
                .items(&flag.choices)
                .default(0)
                .interact_opt()
                .unwrap_or_else(|_| process::exit(0));
            if let Some(idx) = selection {
                flags.push(format!("--{}", flag.long));
                flags.push(flag.choices[idx].clone());
            }
        } else if flag.takes_value {
            let prompt_label = if flag.description.is_empty() {
                flag.name.clone()
            } else {
                format!("{} ({})", flag.name, flag.description)
            };
            let val: String = Input::new()
                .with_prompt(prompt_label)
                .allow_empty(!flag.required)
                .interact_text()
                .unwrap_or_else(|_| process::exit(0));

            if !val.is_empty() {
                if flag.validate_as_number
                    && val.parse::<isize>().is_err()
                    && val.parse::<f32>().is_err()
                {
                    eprintln!(
                        "{} flag `{}` expects a numerical value",
                        "ERROR:".red(),
                        flag.name
                    );
                    process::exit(1);
                }
                flags.push(format!("--{}", flag.long));
                flags.push(val);
            }
        } else {
            let enabled = Confirm::new()
                .with_prompt(&flag.name)
                .default(false)
                .interact_opt()
                .unwrap_or_else(|_| process::exit(0));
            if enabled == Some(true) {
                flags.push(format!("--{}", flag.long));
            }
        }
    }

    (positional, flags)
}

fn execute(cmd: &Command, breadcrumb: &[String], maskfile_arg: &Option<String>) {
    let has_prompts = !cmd.required_args.is_empty()
        || !cmd.optional_args.is_empty()
        || cmd.named_flags.iter().any(|f| f.name != "verbose");

    // Build the full command path: breadcrumb + command name
    let mut cmd_parts: Vec<&str> = breadcrumb.iter().map(|s| s.as_str()).collect();
    cmd_parts.push(&cmd.name);
    let display_path = cmd_parts.join(" > ");

    let (positional, flags) = if has_prompts {
        println!("\n{} {}\n", "Selected:".green().bold(), display_path.bold());
        prompt_arguments(cmd)
    } else {
        (vec![], vec![])
    };

    println!("\n{} {}\n", "Running:".cyan().bold(), display_path.bold());

    // Build mask subprocess command
    let mut child = process::Command::new("mask");

    if let Some(ref path) = maskfile_arg {
        child.arg("--maskfile").arg(path);
    }

    // Add the command path (subcommands as separate args)
    for part in &cmd_parts {
        child.arg(part);
    }

    // Add flags then positional args
    for flag in &flags {
        child.arg(flag);
    }
    for arg in &positional {
        child.arg(arg);
    }

    match child.status() {
        Ok(status) => {
            process::exit(status.code().unwrap_or(0));
        }
        Err(err) => {
            eprintln!("{} {}", "ERROR:".red(), err);
            process::exit(1);
        }
    }
}

pub fn run(
    commands: &[Command],
    maskfile_arg: &Option<String>,
    preview_pos: &str,
    sections: &HashMap<String, String>,
    start_path: &[String],
) {
    if !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        eprintln!("{} interactive mode requires a TTY", "ERROR:".red());
        process::exit(1);
    }

    if commands.is_empty() {
        eprintln!("No executable commands found in maskfile");
        process::exit(1);
    }

    crate::highlight::preload();

    let mut stack: Vec<(&[Command], Vec<String>)> = vec![];
    let mut current_commands: &[Command] = commands;
    let mut breadcrumb: Vec<String> = vec![];

    // Descend to the requested command, keeping the levels above on the stack
    // so `←` / `Esc` walk back up to the root as usual.
    for name in start_path {
        match current_commands.iter().find(|c| &c.name == name) {
            Some(cmd) if !cmd.subcommands.is_empty() => {
                stack.push((current_commands, breadcrumb.clone()));
                breadcrumb.push(cmd.name.clone());
                current_commands = &cmd.subcommands;
            }
            _ => break,
        }
    }

    loop {
        let result = run_skim(current_commands, &breadcrumb, preview_pos, sections);

        let (index, key) = match result {
            Some(r) => r,
            None => {
                // Esc: go back or quit
                if let Some((prev_commands, prev_breadcrumb)) = stack.pop() {
                    current_commands = prev_commands;
                    breadcrumb = prev_breadcrumb;
                    continue;
                }
                return;
            }
        };

        let cmd = &current_commands[index];

        match key {
            Key::Left => {
                if let Some((prev_commands, prev_breadcrumb)) = stack.pop() {
                    current_commands = prev_commands;
                    breadcrumb = prev_breadcrumb;
                }
            }
            Key::Right => {
                if !cmd.subcommands.is_empty() {
                    stack.push((current_commands, breadcrumb.clone()));
                    breadcrumb.push(cmd.name.clone());
                    current_commands = &current_commands[index].subcommands;
                }
            }
            Key::Enter | _ => {
                if cmd.script.is_some() {
                    execute(cmd, &breadcrumb, maskfile_arg);
                    return;
                } else if !cmd.subcommands.is_empty() {
                    stack.push((current_commands, breadcrumb.clone()));
                    breadcrumb.push(cmd.name.clone());
                    current_commands = &current_commands[index].subcommands;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::preview_size;

    #[test]
    fn a_short_list_leaves_the_rest_of_the_screen_to_the_preview() {
        // 6 items, a 1-line header, the match count and the prompt: 9 rows.
        assert_eq!(preview_size("down", 60, 6, 1), "51");
        assert_eq!(preview_size("up", 60, 6, 3), "49");
    }

    #[test]
    fn a_long_list_keeps_half_the_screen() {
        assert_eq!(preview_size("down", 40, 30, 1), "50%");
    }

    #[test]
    fn a_preview_beside_the_list_takes_half_the_width() {
        assert_eq!(preview_size("right", 60, 6, 1), "50%");
        assert_eq!(preview_size("left", 60, 6, 1), "50%");
    }

    #[test]
    fn an_unknown_terminal_height_falls_back_to_half() {
        assert_eq!(preview_size("down", 0, 6, 1), "50%");
    }
}
