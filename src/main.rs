//! robotscheck: ask a robots.txt file whether a crawler may fetch a URL.
//!
//! Follows RFC 9309: the most specific user-agent group applies, the longest
//! matching rule wins, and Allow wins a tie. No dependencies.

use std::io::Read;
use std::process::ExitCode;
use std::{env, fs, io};

/// Crawlers checked by `--all`: the big search engines and the AI ones.
const KNOWN: [&str; 9] = [
    "Googlebot",
    "Bingbot",
    "Applebot",
    "GPTBot",
    "ChatGPT-User",
    "ClaudeBot",
    "PerplexityBot",
    "CCBot",
    "Google-Extended",
];

const USAGE: &str = "usage: robotscheck <robots.txt | -> <url-or-path>... [--agent NAME] [--all]";

#[derive(Debug, PartialEq)]
struct Rule {
    allow: bool,
    pattern: String,
    line: usize,
}

struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
}

/// The part of a user-agent that robots.txt matches on: "Googlebot/2.1" is "googlebot".
fn token(agent: &str) -> String {
    let agent = agent.trim();
    if agent == "*" {
        return "*".to_string();
    }
    agent
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>()
        .to_ascii_lowercase()
}

fn parse(text: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    // True while reading the user-agent lines that open a group.
    let mut opening = false;
    for (index, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("");
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "user-agent" => {
                if !opening {
                    groups.push(Group {
                        agents: Vec::new(),
                        rules: Vec::new(),
                    });
                    opening = true;
                }
                if let Some(group) = groups.last_mut() {
                    group.agents.push(token(value));
                }
            }
            key @ ("allow" | "disallow") => {
                opening = false;
                // An empty rule ("Disallow:") blocks nothing, so it is dropped.
                if let (Some(group), false) = (groups.last_mut(), value.is_empty()) {
                    group.rules.push(Rule {
                        allow: key == "allow",
                        pattern: value.to_string(),
                        line: index + 1,
                    });
                }
            }
            _ => {}
        }
    }
    groups
}

/// The rules that apply to one crawler: its own groups, or the `*` groups if it has none.
fn rules_for<'a>(groups: &'a [Group], agent: &str) -> Vec<&'a Rule> {
    let wanted = token(agent);
    let named = groups.iter().any(|g| g.agents.contains(&wanted));
    let key = if named { wanted } else { "*".to_string() };
    groups
        .iter()
        .filter(|g| g.agents.contains(&key))
        .flat_map(|g| g.rules.iter())
        .collect()
}

/// Does a rule's path pattern match? `*` is any run of characters, a final `$` ends the path.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(stripped) => (stripped, true),
        None => (pattern, false),
    };
    let mut pieces = pattern.split('*');
    let Some(mut rest) = path.strip_prefix(pieces.next().unwrap_or("")) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    for (index, piece) in pieces.iter().enumerate() {
        if anchored && index + 1 == pieces.len() {
            return rest.ends_with(piece);
        }
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    !anchored || rest.is_empty()
}

/// The rule that decides a path, if any. No rule means the path is allowed.
fn deciding<'a>(rules: &[&'a Rule], path: &str) -> Option<&'a Rule> {
    rules
        .iter()
        .copied()
        .filter(|rule| matches(&rule.pattern, path))
        .max_by_key(|rule| (rule.pattern.len(), rule.allow))
}

/// Turn a full URL or a bare path into the path-and-query robots.txt rules are written against.
fn path_of(target: &str) -> String {
    let rest = match target.split_once("://") {
        Some((_, after)) => after.find(['/', '?']).map_or("", |at| &after[at..]),
        None => target,
    };
    let rest = rest.split('#').next().unwrap_or("");
    if rest.starts_with('/') {
        rest.to_string()
    } else {
        format!("/{rest}")
    }
}

fn report(groups: &[Group], agent: &str, path: &str) -> (bool, String) {
    let rules = rules_for(groups, agent);
    match deciding(&rules, path) {
        Some(rule) => {
            let word = if rule.allow { "Allow" } else { "Disallow" };
            let verdict = if rule.allow { "allowed" } else { "BLOCKED" };
            (
                rule.allow,
                format!(
                    "{verdict}  {agent:<16} {path}  (line {}: {word}: {})",
                    rule.line, rule.pattern
                ),
            )
        }
        None => (
            true,
            format!("allowed  {agent:<16} {path}  (no rule matches)"),
        ),
    }
}

fn run(args: &[String]) -> Result<bool, String> {
    let mut agents: Vec<String> = Vec::new();
    let mut positional: Vec<&str> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--agent" => agents.push(args.next().ok_or(USAGE)?.clone()),
            "--all" => agents.extend(KNOWN.iter().map(|name| name.to_string())),
            "--help" | "-h" => return Err(USAGE.to_string()),
            "-" => positional.push("-"),
            flag if flag.starts_with('-') => return Err(format!("unknown option {flag}\n{USAGE}")),
            other => positional.push(other),
        }
    }
    let Some((file, targets)) = positional.split_first().filter(|(_, t)| !t.is_empty()) else {
        return Err(USAGE.to_string());
    };
    let text = if *file == "-" {
        let mut text = String::new();
        io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| format!("cannot read standard input: {e}"))?;
        text
    } else {
        fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?
    };
    if agents.is_empty() {
        agents.push("*".to_string());
    }
    let groups = parse(&text);
    let mut all_allowed = true;
    for target in targets {
        let path = path_of(target);
        for agent in &agents {
            let (allowed, line) = report(&groups, agent, &path);
            println!("{line}");
            all_allowed &= allowed;
        }
    }
    Ok(all_allowed)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# comments and blank lines are skipped
User-agent: *
Disallow: /private/
Allow: /private/press/
Disallow: /*.pdf$
Disallow: /search

User-agent: GPTBot
User-agent: CCBot
Disallow: /

User-agent: Googlebot
Disallow:
Sitemap: https://example.com/sitemap.xml
";

    fn allowed(agent: &str, path: &str) -> bool {
        report(&parse(SAMPLE), agent, path).0
    }

    #[test]
    fn longest_rule_wins() {
        assert!(!allowed("*", "/private/notes"));
        assert!(allowed("*", "/private/press/2026"));
        assert!(allowed("*", "/blog"));
    }

    #[test]
    fn allow_wins_a_tie() {
        let groups = parse("User-agent: *\nDisallow: /page\nAllow: /page\n");
        assert!(report(&groups, "*", "/page").0);
    }

    #[test]
    fn wildcards_and_end_anchor() {
        assert!(!allowed("*", "/files/report.pdf"));
        assert!(allowed("*", "/files/report.pdf?download=1"));
        assert!(matches("/a*b*c", "/a-x-b-y-c-z"));
        assert!(!matches("/a*b$", "/a-b-c"));
        assert!(matches("/a*b$", "/ab-b"));
        assert!(matches("/exact$", "/exact"));
        assert!(!matches("/exact$", "/exact/more"));
    }

    #[test]
    fn prefix_match_covers_longer_paths() {
        assert!(!allowed("*", "/search?q=chairs"));
        assert!(!allowed("*", "/searching"));
    }

    #[test]
    fn a_named_group_replaces_the_star_group() {
        assert!(!allowed("GPTBot", "/blog"));
        assert!(!allowed("ccbot", "/blog"));
        // Googlebot has its own group with nothing blocked, so the * rules do not apply to it.
        assert!(allowed("Googlebot", "/private/notes"));
        assert!(allowed(
            "Googlebot/2.1 (+http://www.google.com/bot.html)",
            "/search"
        ));
    }

    #[test]
    fn unknown_crawlers_fall_back_to_star() {
        assert!(!allowed("SomeOtherBot", "/private/notes"));
        assert!(allowed("SomeOtherBot", "/"));
    }

    #[test]
    fn groups_for_the_same_crawler_are_merged() {
        let groups = parse("User-agent: a\nDisallow: /x\n\nUser-agent: b\nDisallow: /\n\nUser-agent: a\nDisallow: /y\n");
        assert!(!report(&groups, "a", "/x").0);
        assert!(!report(&groups, "a", "/y").0);
        assert!(report(&groups, "a", "/z").0);
    }

    #[test]
    fn an_empty_file_allows_everything() {
        assert!(report(&parse(""), "Googlebot", "/anything").0);
    }

    #[test]
    fn urls_are_reduced_to_path_and_query() {
        assert_eq!(path_of("https://example.com/a/b?c=1#top"), "/a/b?c=1");
        assert_eq!(path_of("https://example.com"), "/");
        assert_eq!(path_of("https://example.com?x=1"), "/?x=1");
        assert_eq!(path_of("/already/a/path"), "/already/a/path");
        assert_eq!(path_of("no-slash"), "/no-slash");
    }

    #[test]
    fn the_report_names_the_deciding_line() {
        let (ok, line) = report(&parse(SAMPLE), "*", "/private/notes");
        assert!(!ok);
        assert!(line.contains("line 3: Disallow: /private/"), "{line}");
    }

    #[test]
    fn bad_arguments_are_refused() {
        assert!(run(&[]).is_err());
        assert!(run(&["robots.txt".to_string()]).is_err());
        assert!(run(&["--nope".to_string()]).is_err());
    }
}
