//! What is particular to `claude` and `codex`: where they are, how to start them without any tool, and what the lines
//! they print mean.

use crate::{Brain, Problem, Runner};
use chrono::{DateTime, Local, TimeDelta};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The app may be started from Finder or the Start menu, where PATH may hold only the system's folders.
fn folders() -> Vec<PathBuf> {
    let home = std::env::home_dir().unwrap_or_default();
    let mut v: Vec<PathBuf> =
        std::env::current_exe().ok().and_then(|e| tools_beside(e.parent()?)).into_iter().collect();
    v.push(home.join(".local/bin"));
    if cfg!(windows) {
        for (k, d) in
            [("LOCALAPPDATA", "Programs/claude"), ("LOCALAPPDATA", "Microsoft/WinGet/Links"), ("APPDATA", "npm")]
        {
            v.extend(std::env::var_os(k).map(|f| PathBuf::from(f).join(d)));
        }
    } else {
        v.extend(["/opt/homebrew/bin".into(), "/usr/local/bin".into(), home.join(".npm-global/bin")]);
    }
    v.push(home.join(".bun/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    v.extend(std::env::split_paths(&path).filter(|p| p.is_absolute()));
    if !cfg!(windows) {
        v.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
    v
}

/// The tools that came with the app, or in AI Suite those all its apps share, beside their folders. The Agent's panel
/// looks in the same order.
fn tools_beside(app: &Path) -> Option<PathBuf> {
    let places = [Some(app), app.parent()];
    places.into_iter().flatten().map(|p| p.join("tools")).find(|t| t.join("uv.exe").is_file())
}

/// The folders the programs are looked for in, as a PATH.
pub fn search_path() -> std::ffi::OsString {
    std::env::join_paths(folders()).unwrap_or_default()
}

#[cfg(unix)]
fn runs(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn runs(p: &Path) -> bool {
    p.is_file()
}

/// npm puts a `.cmd` file in its folder that starts the real program. Windows cannot hand our long arguments (JSON,
/// several lines) to a `.cmd`, so the real one is looked for.
#[cfg(windows)]
fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    let exe = format!("{name}.exe");
    let direct = folder.join(&exe);
    if runs(&direct) {
        return Some(direct);
    }
    let maker = if name == "claude" { "@anthropic-ai" } else { "@openai" };
    let packages = folder.join("node_modules").join(maker);
    fn look(dir: &Path, exe: &str, deep: u8) -> Option<PathBuf> {
        let all: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
        if let Some(p) = all.iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(exe)))
        {
            return Some(p.clone());
        }
        // never the program of another kind of computer
        let other = if cfg!(target_arch = "aarch64") { "x86_64" } else { "aarch64" };
        let fits = |p: &&PathBuf| !p.to_string_lossy().contains(other) && !p.ends_with("win32-arm64");
        all.iter().filter(|p| deep > 0 && p.is_dir()).filter(fits).find_map(|p| look(p, exe, deep - 1))
    }
    look(&packages, &exe, 6)
}

#[cfg(unix)]
fn in_folder(folder: &Path, name: &str) -> Option<PathBuf> {
    Some(folder.join(name)).filter(|p| runs(p))
}

pub fn find(r: &Runner, brain: Brain) -> Option<PathBuf> {
    let (given, name) = match brain {
        Brain::Claude => (&r.claude, "claude"),
        Brain::ChatGpt => (&r.codex, "codex"),
    };
    match given {
        Some(p) => Some(p.clone()).filter(|p| runs(p)),
        None => folders().into_iter().find_map(|f| in_folder(&f, name)),
    }
}

/// Only what the login and the network need. Everything else could change the account or the behaviour
/// (ANTHROPIC_*, OPENAI_*, CLAUDE_CODE_*, CLAUDECODE).
const KEEP: &[&str] = &[
    "USER",
    "LOGNAME",
    "TMPDIR",
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    "TZ",
    "__CF_USER_TEXT_ENCODING",
    // Windows: without these a program does not start, or does not find its login
    "USERPROFILE",
    "USERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "TEMP",
    "TMP",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
    "CLAUDE_CODE_GIT_BASH_PATH",
];

fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.env_clear();
    c.env("HOME", std::env::home_dir().unwrap_or_default());
    c.env("LANG", std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into()));
    if let Ok(p) = std::env::join_paths(folders()) {
        c.env("PATH", p);
    }
    for k in KEEP {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c
}

pub fn login(brain: Brain, program: &Path) -> Command {
    let mut c = command(program);
    match brain {
        Brain::Claude => c.args(["auth", "login"]),
        Brain::ChatGpt => c.arg("login"),
    };
    c
}

pub fn logout(brain: Brain, program: &Path) -> Command {
    let mut c = command(program);
    match brain {
        Brain::Claude => c.args(["auth", "logout"]),
        Brain::ChatGpt => c.arg("logout"),
    };
    c
}

/// Succeeds when somebody is signed in. It answers from the program's own files.
pub fn status(brain: Brain, program: &Path) -> Command {
    let mut c = command(program);
    match brain {
        Brain::Claude => c.args(["auth", "status"]),
        Brain::ChatGpt => c.args(["login", "status"]),
    };
    c
}

/// Claude Code with no tools, no MCP servers, and nothing of the writer's settings, memory, plugins or CLAUDE.md.
/// The prompt goes in on stdin: a command line can be read by every program on the Mac.
pub fn claude(program: &Path, folder: &Path, system: &str, schema: &Value) -> Command {
    let mut c = command(program);
    c.current_dir(folder)
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args(["--tools", "", "--strict-mcp-config", "--setting-sources", "", "--safe-mode"])
        .args(["--disable-slash-commands", "--no-session-persistence", "--no-chrome"])
        .arg("--json-schema")
        .arg(schema.to_string())
        .arg("--system-prompt")
        .arg(system);
    c
}

/// Asks codex which models it knows. It answers from its own files.
pub fn codex_models(program: &Path) -> Command {
    let mut c = command(program);
    c.args(["debug", "models"]);
    c
}

/// The model list says which tools a model is given, whatever the settings say. This is the same list with every tool
/// taken out and our own system prompt in.
pub fn without_tools(models: &str, system: &str) -> Option<String> {
    let mut v: Value = serde_json::from_str(models).ok()?;
    let list = v.get_mut("models")?.as_array_mut().filter(|l| !l.is_empty())?;
    for m in list {
        let m = m.as_object_mut()?;
        for k in ["tool_mode", "multi_agent_version", "apply_patch_tool_type", "model_messages"] {
            m.insert(k.into(), Value::Null);
        }
        m.insert("experimental_supported_tools".into(), json!([]));
        m.insert("supports_search_tool".into(), json!(false));
        m.insert("shell_type".into(), json!("disabled"));
        m.insert("base_instructions".into(), json!(system));
    }
    Some(v.to_string())
}

const FEATURES_OFF: [&str; 24] = [
    "shell_tool",
    "unified_exec",
    "code_mode_host",
    "view_image",
    "image_generation",
    "apps",
    "plugins",
    "remote_plugin",
    "browser_use",
    "browser_use_external",
    "in_app_browser",
    "in_app_local_automation",
    "computer_use",
    "multi_agent",
    "hooks",
    "memories",
    "goals",
    "sleep_tool",
    "tool_suggest",
    "skill_search",
    "skill_mcp_dependency_install",
    "shell_snapshot",
    "workspace_dependencies",
    "auth_elicitation",
];

/// Codex with every tool off. If one came back all the same, its sandbox may not read a single file: `read-only`
/// would let it read the whole Mac, so a permission profile of our own takes its place.
/// `--strict-config`: a version that does not know one of these settings must refuse, not ignore it.
pub fn codex(program: &Path, folder: &Path, models: &Path, schema: &Path) -> Command {
    let quoted = |p: &Path| Value::from(p.to_string_lossy()).to_string();
    let mut c = command(program);
    c.current_dir(folder)
        .args(["exec", "--strict-config", "--ignore-user-config", "--ignore-rules", "--ephemeral"])
        .args(["--skip-git-repo-check", "--json", "--color", "never", "-C"])
        .arg(folder)
        .arg("--output-schema")
        .arg(schema);
    let mut set = |s: String| {
        c.arg("-c").arg(s);
    };
    set(format!("model_catalog_json={}", quoted(models)));
    set(r#"default_permissions="scriptai""#.into());
    set(r#"permissions.scriptai={filesystem={":root"="deny"},network={enabled=false}}"#.into());
    for s in [
        r#"approval_policy="never""#,
        r#"web_search="disabled""#,
        "mcp_servers={}",
        "tools.experimental_request_user_input={enabled=false}",
        "project_doc_max_bytes=0",
        "skills.include_instructions=false",
        "skills.bundled.enabled=false",
        "include_apps_instructions=false",
        "include_permissions_instructions=false",
        "include_collaboration_mode_instructions=false",
        "include_environment_context=false",
        r#"history.persistence="none""#,
        "analytics.enabled=false",
    ] {
        set(s.into());
    }
    for f in FEATURES_OFF {
        set(format!("features.{f}=false"));
    }
    c.arg("-");
    c
}

/// What one printed line means.
#[derive(Debug, PartialEq)]
pub enum Seen {
    Nothing,
    /// The answer is on its way.
    Writing,
    /// It tries again by itself. If nothing better comes in this time, that is the problem.
    Stuck(Problem, Duration),
    /// It has, or used, a tool. It must be stopped.
    Tool(String),
    Answer(Value),
    /// It answered, but not in the agreed form.
    Bad(&'static str),
    Failed(Problem),
}

/// Reads one program's lines.
pub struct Lines {
    brain: Brain,
    /// When the plan's limit opens again.
    opens: Option<String>,
    said: Option<String>,
}

const NOT_JSON: &str = "it was not one JSON object in the agreed form";
const PATIENCE: Duration = Duration::from_secs(8);

impl Lines {
    pub fn new(brain: Brain) -> Self {
        Lines { brain, opens: None, said: None }
    }

    pub fn read(&mut self, line: &str) -> Seen {
        let Ok(v) = serde_json::from_str::<Value>(line) else { return Seen::Nothing };
        match self.brain {
            Brain::Claude => self.claude(&v),
            Brain::ChatGpt => self.codex(&v),
        }
    }

    fn claude(&mut self, v: &Value) -> Seen {
        match (str(v, "type"), str(v, "subtype")) {
            ("system", "init") => {
                let tools = v["tools"].as_array().into_iter().flatten().filter_map(Value::as_str);
                match tools.into_iter().find(|t| *t != "StructuredOutput") {
                    Some(t) => Seen::Tool(t.into()),
                    None => Seen::Nothing,
                }
            }
            ("system", "api_retry") => match v["error_status"].as_u64() {
                None => Seen::Stuck(Problem::Offline, PATIENCE),
                Some(401 | 403) => Seen::Stuck(Problem::SignedOut(self.brain), PATIENCE),
                Some(429) => Seen::Stuck(self.quota(""), Duration::from_secs(30)),
                Some(_) => Seen::Nothing,
            },
            ("rate_limit_event", _) => {
                let info = &v["rate_limit_info"];
                if str(info, "status") == "rejected"
                    && let Some(t) = info["resetsAt"].as_i64()
                {
                    self.opens = clock(t);
                }
                Seen::Nothing
            }
            ("stream_event", _) => block(&v["event"]["content_block"]),
            ("assistant", _) if v["is_api_error_message"] == true || !v["error"].is_null() => Seen::Nothing,
            ("assistant", _) => {
                let all = v["message"]["content"].as_array().into_iter().flatten().map(block);
                all.fold(Seen::Nothing, |a, b| if matches!(a, Seen::Tool(_)) || b == Seen::Nothing { a } else { b })
            }
            ("result", kind) => {
                let text = str(v, "result");
                if kind == "error_max_structured_output_retries" {
                    Seen::Bad(NOT_JSON)
                } else if v["is_error"] == true || kind != "success" {
                    let errors = v["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
                    let all: Vec<&str> = std::iter::once(text).chain(errors).collect();
                    Seen::Failed(self.problem(&all.join(" ")))
                } else if v["structured_output"].is_object() {
                    Seen::Answer(v["structured_output"].clone())
                } else {
                    object(text)
                }
            }
            _ => Seen::Nothing,
        }
    }

    fn codex(&mut self, v: &Value) -> Seen {
        let kind = str(v, "type");
        match kind {
            "item.started" | "item.updated" | "item.completed" => match str(&v["item"], "type") {
                "agent_message" => {
                    if kind == "item.completed" {
                        self.said = Some(str(&v["item"], "text").into());
                    }
                    Seen::Writing
                }
                "reasoning" | "error" => Seen::Nothing,
                other => Seen::Tool(other.into()),
            },
            "turn.completed" => self.said.as_deref().map_or(Seen::Bad(NOT_JSON), object),
            "turn.failed" => Seen::Failed(self.problem(str(&v["error"], "message"))),
            "error" => match self.problem(str(v, "message")) {
                // it goes on trying; "turn.failed" follows when it gives up
                p @ (Problem::Offline | Problem::SignedOut(_)) => Seen::Stuck(p, PATIENCE),
                _ => Seen::Nothing,
            },
            _ => {
                // other versions of codex name their events differently
                let k = format!("{kind} {}", str(&v["msg"], "type"));
                let tool = ["exec", "command", "tool", "patch", "file", "mcp", "search"].iter().any(|t| k.contains(t));
                if tool { Seen::Tool(k.trim().into()) } else { Seen::Nothing }
            }
        }
    }

    /// Only for what the programs say about themselves, never for an answer: a character may well say "limit".
    pub fn problem(&self, text: &str) -> Problem {
        let t = text.to_lowercase().replace('’', "'");
        let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
        if has(&["hit your", "usage limit", "out of usage", "out of extra usage", "rate limit", "rate_limit"]) {
            self.quota(&t)
        } else if has(&[
            "not logged in",
            "/login",
            "401 unauthorized",
            "failed to authenticate",
            "sign in again",
            "log in again",
            "invalid api key",
            "oauth token",
            "authentication_failed",
        ]) {
            Problem::SignedOut(self.brain)
        } else if has(&[
            "unable to connect",
            "waiting for network",
            "connection failed",
            "connection error",
            "error sending request",
            "enotfound",
            "network is unreachable",
            "failed to lookup",
        ]) {
            Problem::Offline
        } else if has(&["unknown option", "unexpected argument", "unknown configuration", "unknown feature"]) {
            Problem::Other(format!(
                "This version of the {} program does not fit ScriptAI. Update it.",
                self.brain.name()
            ))
        } else {
            // codex passes on the server's JSON as it came
            let inner = serde_json::from_str::<Value>(text).ok();
            let inner = inner.as_ref().and_then(|v| v["error"]["message"].as_str());
            let text = inner.unwrap_or(text);
            let first: String = text.trim().lines().next().unwrap_or("").chars().take(140).collect();
            let name = self.brain.name();
            Problem::Other(match first.is_empty() {
                true => format!("{name} stopped without an answer."),
                false => format!("{name} stopped: {first}"),
            })
        }
    }

    fn quota(&self, lower: &str) -> Problem {
        Problem::Quota { brain: self.brain, opens: self.opens.clone().or_else(|| opening(lower)) }
    }
}

fn str<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// One block of Claude's message. StructuredOutput is how it hands over the JSON; it is not a tool that does anything.
fn block(b: &Value) -> Seen {
    match (str(b, "type"), str(b, "name")) {
        ("text", _) | ("tool_use", "StructuredOutput") => Seen::Writing,
        (t, name) if t.ends_with("tool_use") => Seen::Tool(name.into()),
        _ => Seen::Nothing,
    }
}

fn object(text: &str) -> Seen {
    let t = text.trim();
    let t = t.strip_prefix("```json").or(t.strip_prefix("```")).unwrap_or(t);
    let t = t.strip_suffix("```").unwrap_or(t);
    match serde_json::from_str::<Value>(t) {
        Ok(v) if v.is_object() => Seen::Answer(v),
        _ => Seen::Bad(NOT_JSON),
    }
}

/// "02:30", or "26 Dec 02:30" when that is more than a day away.
fn clock(seconds: i64) -> Option<String> {
    let t = DateTime::from_timestamp(seconds, 0)?.with_timezone(&Local);
    let far = t - Local::now() > TimeDelta::hours(24);
    Some(t.format(if far { "%-d %b %H:%M" } else { "%H:%M" }).to_string())
}

/// The time in "resets 2:30am", "try again at 12:19 pm", "try again at dec 26th, 2026 12:19 pm", "reached|1766543400".
fn opening(lower: &str) -> Option<String> {
    if let Some((_, n)) = lower.split_once("reached|") {
        return clock(n.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?);
    }
    let from = ["resets", "try again at"].iter().find_map(|w| Some(&lower[lower.find(w)? + w.len()..]))?;
    let words: Vec<&str> = from.split_whitespace().take(8).map(|w| w.trim_matches(['.', ',', '(', ')'])).collect();
    let day = words.windows(2).find_map(|w| {
        let month = w[0].get(..3).filter(|m| MONTHS.contains(m))?;
        let n: u32 = w[1].trim_end_matches(char::is_alphabetic).parse().ok()?;
        Some(format!("{n} {}{} ", month[..1].to_uppercase(), &month[1..]))
    });
    let time = words.iter().enumerate().find_map(|(i, w)| {
        let half = ["am", "pm"].into_iter().find(|h| w.ends_with(h) || words.get(i + 1) == Some(h));
        let digits = w.trim_end_matches(['a', 'p', 'm']);
        let (h, m) = digits.split_once(':').unwrap_or((digits, "0"));
        if half.is_none() && !digits.contains(':') {
            return None;
        }
        let (mut h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        if let Some(half) = half {
            h = h % 12 + if half == "pm" { 12 } else { 0 };
        }
        (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
    })?;
    Some(day.unwrap_or_default() + &time)
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
