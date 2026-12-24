//! A made-up brain for tests and pictures: a shell script in place of `claude`.

use sa_ai::Runner;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Fake {
    pub dir: PathBuf,
    pub runner: Runner,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `$n` is 1 on its first run, 2 on its second… What it was given is kept in `in1`, `in2`…
pub fn fake(script: &str) -> Fake {
    static N: AtomicU32 = AtomicU32::new(0);
    let name = format!("sa-ui-assist-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let dir = std::env::temp_dir().join(name);
    std::fs::create_dir_all(&dir).expect("a folder");
    let head = r#"#!/bin/sh
dir=$(dirname "$0")
echo x >> "$dir/runs"; n=$(wc -l < "$dir/runs" | tr -d ' ')
cat > "$dir/in$n"
"#;
    // written under another name first: a file still open for writing cannot be run
    std::fs::write(dir.join("new"), format!("{head}{script}\n")).expect("the script");
    std::fs::set_permissions(dir.join("new"), std::fs::Permissions::from_mode(0o755)).expect("its rights");
    std::fs::rename(dir.join("new"), dir.join("brain")).expect("its name");
    let mut runner = Runner::new(dir.join("work"));
    runner.claude = Some(dir.join("brain"));
    // never the writer's own program
    runner.codex = Some(Path::new("/nowhere/codex").into());
    Fake { dir, runner }
}

/// The line `claude` ends with. `json`: the fields of the answer.
pub fn says(json: &str) -> String {
    let v = format!("{{{json},\"need_scenes\":[],\"need_why\":\"\"}}");
    result(&v)
}

pub fn needs(scene: &str, why: &str) -> String {
    result(&format!("{{\"answer\":\"\",\"evidence\":[],\"need_scenes\":[\"{scene}\"],\"need_why\":\"{why}\"}}"))
}

fn result(v: &str) -> String {
    format!(
        "cat <<'END'\n{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"\",\
         \"structured_output\":{v}}}\nEND\n"
    )
}

/// The way `claude` ends when something is wrong.
pub fn fails(text: &str) -> String {
    format!(
        "cat <<'END'\n{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":true,\"result\":\"{text}\"}}\nEND\nexit 1"
    )
}
