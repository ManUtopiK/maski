use crate::md4x;
use crate::types::Command;

// The style md4x gives headings, so the command name reads as the title.
const TITLE: &str = "\x1b[1;35m";
const BOLD: &str = "\x1b[1m";
// The gray md4x's dimmed text ends up in once cleaned up for skim.
const GRAY: &str = "\x1b[38;5;245m";
const RESET: &str = "\x1b[0m";

/// What sits on top of a command's preview: its name, how to call it and what
/// it does.
pub struct Banner {
    /// Full path of the command, as typed after `mask`: `db migrate`.
    pub path: String,
    /// Arguments and flags: `<target> [-r --release]`.
    pub usage: String,
    /// The task description, as markdown. Empty when there is none.
    pub description: String,
}

impl Banner {
    pub fn new(cmd: &Command, breadcrumb: &[String], description: String) -> Self {
        let mut path = breadcrumb.to_vec();
        path.push(cmd.name.clone());
        Banner { path: path.join(" "), usage: usage(cmd), description }
    }

    /// The banner as ANSI lines, ending with a rule `width` columns wide.
    pub fn render(&self, width: usize) -> String {
        let mut out = format!("{TITLE}{}{RESET}", self.path);
        if !self.usage.is_empty() {
            out.push_str(&format!("  {GRAY}{}{RESET}", self.usage));
        }
        out.push('\n');
        if !self.description.is_empty() {
            // md4x closes its own styles with a full reset: bring bold back
            // after each one so the whole description stays bold.
            let rendered = md4x::render_ansi(&self.description, width);
            let bold = rendered.trim_end().replace(RESET, &format!("{RESET}{BOLD}"));
            out.push_str(&format!("{BOLD}{bold}{RESET}\n"));
        }
        out.push_str(&format!("{GRAY}{}{RESET}\n", "─".repeat(width)));
        out
    }
}

/// Split the description off the top of a command's section.
///
/// In a maskfile the description is the blockquote right under the heading.
/// mask's own `description` field cannot be trusted for this: it keeps the
/// *last* blockquote of the section, so an alert further down (`> [!NOTE]`)
/// replaces it.
pub fn split_description(section: &str) -> (String, String) {
    let mut lines = section.lines().peekable();
    let mut description: Vec<&str> = vec![];
    while let Some(line) = lines.peek() {
        let Some(text) = line.strip_prefix('>') else { break };
        let text = text.trim();
        // An alert is content, not a description.
        if description.is_empty() && text.starts_with("[!") {
            break;
        }
        description.push(text);
        lines.next();
    }
    if description.is_empty() {
        return (String::new(), section.to_string());
    }
    let rest: Vec<&str> = lines.collect();
    (description.join(" ").trim().to_string(), rest.join("\n").trim_start().to_string())
}

/// How to call a command: `<required> [optional] -f --flag <value>`. The
/// `verbose` flag mask adds to every command is left out.
fn usage(cmd: &Command) -> String {
    let mut parts: Vec<String> = vec![];
    parts.extend(cmd.required_args.iter().map(|arg| format!("<{}>", arg.name)));
    parts.extend(cmd.optional_args.iter().map(|arg| format!("[{}]", arg.name)));
    for flag in cmd.named_flags.iter().filter(|flag| flag.name != "verbose") {
        let mut names: Vec<String> = vec![];
        if !flag.short.is_empty() {
            names.push(format!("-{}", flag.short));
        }
        if !flag.long.is_empty() {
            names.push(format!("--{}", flag.long));
        }
        let mut spec = names.join(" ");
        if flag.takes_value {
            let value = if flag.choices.is_empty() { flag.name.clone() } else { flag.choices.join("|") };
            spec.push_str(&format!(" <{value}>"));
        }
        parts.push(if flag.required { spec } else { format!("[{spec}]") });
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{NamedFlag, OptionalArg, RequiredArg};

    fn command(name: &str) -> Command {
        Command {
            name: name.to_string(),
            description: String::new(),
            level: 2,
            script: None,
            subcommands: vec![],
            required_args: vec![],
            optional_args: vec![],
            named_flags: vec![],
        }
    }

    fn flag(name: &str, short: &str, takes_value: bool) -> NamedFlag {
        NamedFlag {
            name: name.to_string(),
            short: short.to_string(),
            long: name.replace('_', "-"),
            description: String::new(),
            takes_value,
            choices: vec![],
            required: false,
            validate_as_number: false,
        }
    }

    fn plain(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                for esc in chars.by_ref() {
                    if esc.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn the_leading_blockquote_is_the_description() {
        let (description, rest) = split_description("> Build it.\n\nSome text.");
        assert_eq!(description, "Build it.");
        assert_eq!(rest, "Some text.");
    }

    #[test]
    fn a_description_over_several_lines_is_joined() {
        let (description, rest) = split_description("> Build it\n> for real.\n\nText.");
        assert_eq!(description, "Build it for real.");
        assert_eq!(rest, "Text.");
    }

    #[test]
    fn a_leading_alert_is_not_a_description() {
        let section = "> [!NOTE]\n> Careful.";
        assert_eq!(split_description(section), (String::new(), section.to_string()));
    }

    #[test]
    fn a_blockquote_further_down_is_not_a_description() {
        let section = "Text.\n\n> Quote.";
        assert_eq!(split_description(section), (String::new(), section.to_string()));
    }

    #[test]
    fn usage_lists_arguments_then_flags_without_verbose() {
        let mut cmd = command("build");
        cmd.required_args = vec![RequiredArg { name: "target".into() }];
        cmd.optional_args = vec![OptionalArg { name: "filter".into() }];
        cmd.named_flags = vec![flag("release", "r", false), flag("jobs", "j", true), flag("verbose", "v", false)];
        assert_eq!(usage(&cmd), "<target> [filter] [-r --release] [-j --jobs <jobs>]");
    }

    #[test]
    fn usage_shows_choices_and_required_flags() {
        let mut cmd = command("deploy");
        let mut env = flag("env", "", true);
        env.choices = vec!["staging".into(), "prod".into()];
        env.required = true;
        cmd.named_flags = vec![env];
        assert_eq!(usage(&cmd), "--env <staging|prod>");
    }

    #[test]
    fn banner_shows_path_usage_description_and_rule() {
        let mut cmd = command("migrate");
        cmd.required_args = vec![RequiredArg { name: "steps".into() }];
        let banner = Banner::new(&cmd, &["db".to_string()], "Apply `pending` migrations.".into());
        assert_eq!(
            plain(&banner.render(10)),
            "db migrate  <steps>\nApply pending migrations.\n──────────\n"
        );
    }

    // Closing an inner `**bold**` comes out as a full reset once cleaned up
    // for skim: the rest of the description must turn bold again.
    #[test]
    fn the_description_stays_bold_after_inner_emphasis() {
        let banner = Banner::new(&command("x"), &[], "Run **now** or later.".into());
        let out = banner.render(10);
        let after = &out[out.find("now").unwrap()..out.find("or later").unwrap()];
        assert!(after.ends_with(&format!("{RESET}{BOLD} ")), "{out:?}");
    }

    #[test]
    fn a_banner_without_description_or_usage_is_name_and_rule() {
        let banner = Banner::new(&command("db"), &[], String::new());
        assert_eq!(plain(&banner.render(4)), "db\n────\n");
    }
}
