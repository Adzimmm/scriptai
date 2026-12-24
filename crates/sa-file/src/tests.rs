use crate::save::{Step, save_with};
use crate::*;
use sa_model::{Change, Element, Id, Mark, MarkKind, Note, PaperColor, Project, SceneInfo, Splice, Style, Transaction};
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let d = std::env::temp_dir().join(format!("sa-file-{name}-{}-{n}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn home(&self) -> Home {
        Home(self.0.join("home"))
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn uid() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("test{}x{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

fn project(paragraphs: usize) -> Project {
    let mut p = Project::blank(uid());
    p.paras.clear();
    let kinds = [Element::SceneHeading, Element::Action, Element::Character, Element::Dialogue];
    for i in 0..paragraphs {
        let text = match i % 4 {
            0 => format!("INT. LIGHTHOUSE {i} - NIGHT"),
            1 => format!("PAK MAN pours oil into an old lantern. “Café” 🌧 {i}"),
            2 => "AINA".to_owned(),
            _ => format!("Pak Man, is the big lamp dead? {i}"),
        };
        let para = p.para(kinds[i % 4], text);
        p.paras.push(para);
    }
    Arc::make_mut(&mut p.side).title_page.title = "THE LAST LAMP".into();
    p
}

fn rich() -> Bundle {
    let mut p = project(40);
    {
        let a = Arc::make_mut(&mut p.paras[0]);
        a.scene = Some(Box::new(SceneInfo { summary: "Rain".into(), color: PaperColor::Blue, ..Default::default() }));
        let note = Note { text: "borrow or buy?".into(), ..Default::default() };
        a.marks.push(Mark { id: Id(900), start: 0, end: 3, kind: MarkKind::Note(note) });
        a.set_style(0..4, Style::BOLD, true);
    }
    p.next_id = 901;
    let mut b = Bundle::new(p);
    for i in 1..=3 {
        let v = Version {
            id: i,
            name: format!("Draft {i}"),
            auto: i == 2,
            time: 1000 + i as i64,
            pages: 2,
            project: Arc::new(b.project.clone()),
        };
        b.versions.push(Arc::new(v));
    }
    b.suggestions = serde_json::json!([{ "id": 1, "text": "Lampu" }]);
    b.media = vec![("lamp é.png".into(), Arc::new((0..=255u8).cycle().take(5000).collect()))];
    b
}

/// Type at the end of one paragraph, as the session would.
fn edit(p: &mut Project, at: usize, with: &str) -> Transaction {
    let old = p.paras[at].clone();
    let mut new = (*old).clone();
    let len = new.text.len();
    new.replace(len..len, with);
    let change = Change::Paras(Splice { at, removed: vec![old], inserted: vec![Arc::new(new)] });
    let t = Transaction {
        label: "Typing".into(),
        changes: vec![change],
        before: Default::default(),
        after: Default::default(),
    };
    p.apply(&t);
    t
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

#[test]
fn round_trip() {
    let d = Dir::new("round");
    let (path, b) = (d.at("THE LAST LAMP.scriptai"), rich());
    let stamp = save(&path, &b).unwrap();
    let o = load(&path).unwrap();
    assert_eq!(o.bundle, b);
    assert_eq!(o.stamp.as_ref(), Some(&stamp));
    assert!(o.repaired.is_empty() && !o.read_only, "{:?}", o.repaired);
    // saved again, from what was loaded
    save(&path, &o.bundle).unwrap();
    assert_eq!(load(&path).unwrap().bundle, b);
    assert_eq!(names(&d.0), ["THE LAST LAMP.scriptai"]);
    // empty script, one very long paragraph
    for p in [Project::blank(uid()), {
        let mut p = Project::blank(uid());
        Arc::make_mut(&mut p.paras[0]).text = "é’🌧".repeat(200_000);
        p
    }] {
        let b = Bundle::new(p);
        save(&path, &b).unwrap();
        assert_eq!(load(&path).unwrap().bundle, b);
    }
}

#[test]
fn changed_outside_means_content() {
    let d = Dir::new("outside");
    let path = d.at("a.scriptai");
    let stamp = save(&path, &rich()).unwrap();
    assert!(!changed_outside(&path, &stamp));
    let f = fs::File::options().write(true).open(&path).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
    assert!(!changed_outside(&path, &stamp), "only touched");
    let mut data = fs::read(&path).unwrap();
    let n = data.len() / 2;
    data[n] ^= 1;
    fs::write(&path, data).unwrap();
    assert!(changed_outside(&path, &stamp));
    fs::remove_file(&path).unwrap();
    assert!(changed_outside(&path, &stamp));
}

/// Small random numbers that are the same on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

#[test]
fn damage_never_panics_and_good_lines_survive() {
    let d = Dir::new("damage");
    let path = d.at("a.scriptai");
    let mut b = rich();
    // versions must not stand in for the script here
    b.versions.clear();
    save(&path, &b).unwrap();
    let whole = fs::read(&path).unwrap();
    let script = whole.windows(6).position(|w| w == b"{\"id\":").unwrap();
    let mut rng = Rng(7);
    for _ in 0..150 {
        let cut = rng.below(whole.len());
        fs::write(&path, &whole[..cut]).unwrap();
        if let Ok(o) = load(&path) {
            assert!(!o.repaired.is_empty());
            let n = o.bundle.project.paras.len().min(b.project.paras.len());
            let same = o.bundle.project.paras.iter().zip(&b.project.paras).filter(|(a, b)| a == b).count();
            assert!(same + 1 >= n, "cut at {cut}: {same} of {n}");
        }
    }
    for _ in 0..300 {
        let mut data = whole.clone();
        for _ in 0..1 + rng.below(4) {
            let i = rng.below(data.len());
            data[i] ^= 1 << rng.below(8);
        }
        fs::write(&path, &data).unwrap();
        let _ = load(&path);
    }
    // one damaged byte in the script costs at most one paragraph, in the header of the file none
    for i in (script..script + 2000).step_by(37).chain(0..40) {
        let mut data = whole.clone();
        data[i] ^= 0x55;
        fs::write(&path, &data).unwrap();
        let o = load(&path).unwrap();
        let kept = b.project.paras.iter().filter(|p| o.bundle.project.paras.contains(p)).count();
        assert!(kept + 2 > b.project.paras.len(), "byte {i}: {kept}");
    }
    // the table of contents gone
    let end = whole.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    fs::write(&path, &whole[..end]).unwrap();
    let o = load(&path).unwrap();
    assert_eq!(o.bundle.project, b.project);
    assert_eq!(o.bundle.media, b.media);
    assert!(!o.repaired.is_empty());
}

#[test]
fn bad_and_missing_lines_come_from_the_newest_version() {
    let d = Dir::new("versions");
    let path = d.at("a.scriptai");
    let b = rich();
    save(&path, &b).unwrap();
    let mut data = fs::read(&path).unwrap();
    let find = |data: &[u8], what: &str| data.windows(what.len()).position(|w| w == what.as_bytes()).unwrap();
    // one line that no longer parses, one that parses with a wrong letter
    let a = find(&data, "{\"id\":6,");
    data[a] = b'x';
    let c = find(&data, "is the big lamp dead? 11");
    data[c] = b'I';
    fs::write(&path, &data).unwrap();
    let o = load(&path).unwrap();
    assert_eq!(o.bundle.project.paras, b.project.paras);
    assert!(o.repaired[0].contains("2 damaged paragraphs"), "{:?}", o.repaired);
}

#[test]
fn not_ours_and_hopeless() {
    let d = Dir::new("notours");
    let path = d.at("a.scriptai");
    for data in [&b""[..], b"INT. JETTY - DAWN", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"] {
        fs::write(&path, data).unwrap();
        assert!(matches!(load(&path), Err(FileError::NotOurs)));
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.start_file("word.xml", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(b"<a/>").unwrap();
    fs::write(&path, z.finish().unwrap().into_inner()).unwrap();
    assert!(matches!(load(&path), Err(FileError::NotOurs)));
    save(&path, &rich()).unwrap();
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..60]).unwrap();
    assert!(matches!(load(&path), Err(FileError::Damaged)));
}

/// Make a file as a later ScriptAI might.
fn newer_file(path: &Path, format: &str) {
    let line = r#"{"id":1,"el":"Lyrics","text":"la","mood":"soft"}"#;
    let manifest = serde_json::json!({ "app": "ScriptAI", "format": format, "uid": uid(), "theme": "night" });
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in [
        ("manifest.json", manifest.to_string()),
        ("script.jsonl", format!("{line}\n")),
        ("side.json", r#"{"mood_board":[1,2]}"#.to_owned()),
        ("suggestions.json", "null".to_owned()),
        ("drawings/a.bin", "xyz".to_owned()),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    fs::write(path, z.finish().unwrap().into_inner()).unwrap();
}

#[test]
fn newer_formats() {
    let d = Dir::new("newer");
    let path = d.at("a.scriptai");
    newer_file(&path, "1.3");
    let o = load(&path).unwrap();
    assert!(!o.read_only);
    assert_eq!(o.bundle.project.paras[0].element, Element::General);
    save(&path, &o.bundle).unwrap();
    let mut z = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
    for (name, want) in [
        ("manifest.json", vec!["\"1.3\"", "\"theme\":\"night\""]),
        ("script.jsonl", vec!["\"el\":\"Lyrics\"", "\"mood\":\"soft\""]),
        ("side.json", vec!["mood_board"]),
        ("drawings/a.bin", vec!["xyz"]),
    ] {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut z.by_name(name).unwrap(), &mut s).unwrap();
        for w in want {
            assert!(s.contains(w), "{name} lost {w}: {s}");
        }
    }
    newer_file(&path, "2.0");
    assert!(load(&path).unwrap().read_only);
}

#[test]
fn a_save_stopped_anywhere_leaves_a_whole_file() {
    let d = Dir::new("steps");
    let path = d.at("a.scriptai");
    let old = rich();
    save(&path, &old).unwrap();
    let mut new = old.clone();
    edit(&mut new.project, 1, " more");
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    for stop in [Step::Create, Step::Write, Step::Sync, Step::Check, Step::Rename] {
        let e = save_with(&path, &new, &mut |s| {
            // whole at every moment, not only afterwards
            assert_eq!(load(&path).unwrap().bundle, old);
            if s == stop { Err(std::io::Error::from_raw_os_error(28)) } else { Ok(()) }
        });
        assert!(matches!(e, Err(FileError::DiskFull)), "{stop:?}");
        assert_eq!(load(&path).unwrap().bundle, old);
        assert_eq!(names(&d.0), ["a.scriptai"]);
    }
    save_with(&path, &new, &mut |s| {
        if s == Step::SyncFolder {
            assert_eq!(load(&path).unwrap().bundle, new);
        }
        Ok(())
    })
    .unwrap();
    #[cfg(unix)]
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn saving_a_long_script_is_quick() {
    let d = Dir::new("quick");
    let path = d.at("a.scriptai");
    let mut b = Bundle::new(project(3000));
    for i in 0..20 {
        edit(&mut b.project, i * 7, " x");
        let v = Version {
            id: i as u64,
            name: "v".into(),
            auto: true,
            time: 0,
            pages: 120,
            project: Arc::new(b.project.clone()),
        };
        b.versions.push(Arc::new(v));
    }
    let t = Instant::now();
    save(&path, &b).unwrap();
    let first = t.elapsed();
    let o = load(&path).unwrap();
    let t = Instant::now();
    save(&path, &o.bundle).unwrap();
    let again = t.elapsed();
    println!("first {first:?}, again {again:?}, {} bytes", fs::metadata(&path).unwrap().len());
    assert!(again < Duration::from_secs(1), "{again:?}");
    assert_eq!(load(&path).unwrap().bundle, o.bundle);
}

#[test]
fn unsaved_work_is_found_and_rebuilt() {
    let d = Dir::new("journal");
    let (home, path) = (d.home(), d.at("a.scriptai"));
    let mut b = rich();
    save(&path, &b).unwrap();
    let mut j = Journal::start(&home, &b.project, Some(&path)).unwrap();
    for _ in 0..3 {
        j.record(&edit(&mut b.project, 1, "!"));
    }
    // a second script with no name, at the same time
    let mut other = project(18);
    Arc::make_mut(&mut other.side).title_page.title.clear();
    let mut k = Journal::start(&home, &other, None).unwrap();
    k.record(&edit(&mut other, 0, " again"));
    j.flush();
    assert!(find_unsaved(&home).is_empty(), "both are open");
    drop(j);
    std::thread::sleep(Duration::from_millis(20));
    k.record(&edit(&mut other, 2, "?"));
    drop(k);

    let mut found = find_unsaved(&home);
    assert_eq!(found.len(), 2);
    // times are whole seconds: these two may come in either order
    found.sort_by_key(|u| u.path.is_some());
    assert_eq!((found[0].title.as_str(), found[0].path.as_ref(), found[0].paragraphs), ("", None, 18));
    assert_eq!((found[1].title.as_str(), found[1].paragraphs), ("THE LAST LAMP", 1));
    let o = recover(&found[1]).unwrap();
    assert_eq!(o.bundle.project, b.project);
    assert_eq!(o.bundle.versions, b.versions);
    assert_eq!(o.bundle.media, b.media);
    assert!(o.repaired.is_empty() && o.stamp.is_none());
    assert_eq!(recover(&found[0]).unwrap().bundle.project, other);

    ignore(&home, &found[0]).unwrap();
    assert_eq!(find_unsaved(&home).len(), 1);
    assert_eq!(names(&home.backups().join(&other.uid)).len(), 1);
    // once the recovered script has its own journal the old one goes
    let n = Journal::start(&home, &o.bundle.project, Some(&path)).unwrap();
    n.close();
    assert!(find_unsaved(&home).is_empty());
    assert!(names(&home.recovery()).is_empty());
}

#[test]
fn journal_then_save_then_crash() {
    let d = Dir::new("saved");
    let (home, path) = (d.home(), d.at("a.scriptai"));
    let mut b = Bundle::new(project(12));
    let mut j = Journal::start(&home, &b.project, None).unwrap();
    j.record(&edit(&mut b.project, 1, " one"));
    // the save itself puts the journal on disk first
    save(&path, &b).unwrap();
    assert!(fs::read_to_string(j.file()).unwrap().contains(" one"));
    j.saved(&b.project, Some(&path));
    j.flush();
    let copy = fs::read(j.file()).unwrap();
    drop(j);
    assert!(find_unsaved(&home).is_empty(), "nothing newer than the file");
    assert!(names(&home.recovery()).is_empty());

    // typed after the save, then a half written last line
    fs::write(home.recovery().join("x-1.journal"), &copy).unwrap();
    let mut j = Journal::start(&home, &b.project, Some(&path)).unwrap();
    j.record(&edit(&mut b.project, 2, " two"));
    let file = j.file().to_owned();
    drop(j);
    fs::File::options().append(true).open(&file).unwrap().write_all(b"0badc0de {\"time\":1,\"t\"").unwrap();
    let found = find_unsaved(&home);
    assert_eq!((found.len(), found[0].paragraphs), (1, 1));
    let o = recover(&found[0]).unwrap();
    assert_eq!(o.bundle.project, b.project);
    assert!(o.repaired.is_empty(), "a torn last line is normal");
}

#[test]
fn old_unsaved_work_does_not_go_over_a_newer_file() {
    let d = Dir::new("newer");
    let (home, path) = (d.home(), d.at("a.scriptai"));
    let mut b = Bundle::new(project(12));
    save(&path, &b).unwrap();
    let mut j = Journal::start(&home, &b.project, Some(&path)).unwrap();
    let mut crashed = b.project.clone();
    j.record(&edit(&mut crashed, 1, " one"));
    drop(j);
    // the writer goes on in the file itself, later
    edit(&mut b.project, 3, " later");
    save(&path, &b).unwrap();
    fs::File::options()
        .append(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
    let found = find_unsaved(&home);
    let o = recover(&found[0]).unwrap();
    assert_eq!(o.bundle.project, crashed);
    assert!(!o.repaired.is_empty(), "so it opens with no path");
}

#[test]
fn a_journal_that_cannot_be_written_does_not_stop_the_app() {
    let d = Dir::new("nojournal");
    let home = d.home();
    fs::write(&home.0, "a file where the folder should be").unwrap();
    let mut p = project(4);
    let mut j = Journal::start(&home, &p, None).unwrap();
    assert!(j.error().is_some());
    j.record(&edit(&mut p, 0, " x"));
    j.flush();
    // the disk is good again: everything so far goes in
    fs::remove_file(&home.0).unwrap();
    j.record(&edit(&mut p, 1, " y"));
    j.flush();
    assert_eq!(j.error(), None);
    // the folder removed under our feet
    fs::remove_dir_all(&home.0).unwrap();
    j.record(&edit(&mut p, 2, " z"));
    drop(j);
    assert_eq!(recover(&find_unsaved(&home)[0]).unwrap().bundle.project, p);
}

/// Run by `a_killed_app_loses_little`: types until it is killed.
#[test]
fn child_that_types() {
    let Some(home) = std::env::var_os("SA_FILE_CHILD") else { return };
    let mut p = project(2);
    Arc::make_mut(&mut p.paras[0]).text.clear();
    let mut j = Journal::start(&Home(home.into()), &p, None).unwrap();
    let start = Instant::now();
    loop {
        // each edit says when it was made
        j.record(&edit(&mut p, 0, &format!("{};", start.elapsed().as_millis())));
        println!("T{}", start.elapsed().as_millis());
        std::io::stdout().flush().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        assert!(start.elapsed() < Duration::from_secs(30));
    }
}

#[test]
fn a_killed_app_loses_little() {
    let d = Dir::new("kill");
    let home = d.home();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::child_that_types", "--nocapture"])
        .env("SA_FILE_CHILD", &home.0)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut last = 0u64;
    let mut running_was_hidden = false;
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines() {
        // the test runner may print on the same line
        let line = line.unwrap();
        let Some(t) = line.rsplit_once('T').and_then(|(_, n)| n.parse().ok()) else { continue };
        last = t;
        if last > 3500 {
            running_was_hidden = find_unsaved(&home).is_empty();
            break;
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(running_was_hidden);
    let found = find_unsaved(&home);
    assert_eq!(found.len(), 1);
    let p = recover(&found[0]).unwrap().bundle.project;
    let kept: u64 = p.paras[0].text.trim_end_matches(';').rsplit(';').next().unwrap().parse().unwrap();
    println!("typed until {last} ms, kept until {kept} ms");
    assert!(last - kept <= 2000, "lost {} ms", last - kept);
}

#[test]
fn backup_limits() {
    let d = Dir::new("backups");
    let (home, path) = (d.home(), d.at("a.scriptai"));
    back_up(&home, &path, "u").unwrap();
    assert!(!home.backups().exists(), "no file yet, nothing to copy");
    fs::write(&path, [1; 1000]).unwrap();
    let dir = home.backups().join("u");
    fs::create_dir_all(&dir).unwrap();
    let now = chrono::Local::now().naive_local();
    // three a day for 40 days, then 25 in the last hour
    let old =
        (1..40).flat_map(|day| (0..3).map(move |i| now - chrono::Duration::days(day) - chrono::Duration::seconds(i)));
    for t in old.chain((1..=25).map(|i| now - chrono::Duration::seconds(i * 2))) {
        fs::write(dir.join(format!("{}.scriptai", t.format("%Y-%m-%d %H.%M.%S"))), [0; 1000]).unwrap();
    }
    fs::write(dir.join("keep.journal"), "x").unwrap();
    back_up(&home, &path, "u").unwrap();
    let n = names(&dir).iter().filter(|n| n.ends_with(".scriptai")).count();
    // the last 20, one for each of the 29 days before today, and today's is among the 20
    assert!((48..=50).contains(&n), "{n}");
    let newest = dir.join(&names(&dir)[names(&dir).len() - 2]);
    assert_eq!(fs::read(&newest).unwrap(), [1; 1000]);
    crate::store::prune(&home, &dir, &newest, now, 5000);
    let left = names(&dir);
    assert_eq!(left.iter().filter(|n| n.ends_with(".scriptai")).count(), 5, "{left:?}");
    assert!(newest.exists() && left.contains(&"keep.journal".to_owned()));
}

#[test]
fn recent_files() {
    let d = Dir::new("recent");
    let home = d.home();
    assert!(recents(&home).is_empty());
    for i in 0..25 {
        let path = d.at(&format!("{i}.scriptai"));
        fs::write(&path, "x").unwrap();
        add_recent(&home, Recent { path, title: "THE LAST LAMP".into(), time: i, ..Default::default() });
    }
    let r = recents(&home);
    assert_eq!((r.len(), r[0].time, r[19].time), (20, 24, 5));
    fs::remove_file(d.at("24.scriptai")).unwrap();
    add_recent(&home, Recent { path: d.at("7.scriptai"), time: 99, ..Default::default() });
    let r = recents(&home);
    assert_eq!((r.len(), r[0].time, r[1].time), (19, 99, 23));
    fs::write(home.0.join("recent.json"), "{broken").unwrap();
    assert!(recents(&home).is_empty());
}

#[test]
fn own_templates_come_in_and_stay_in_their_folder() {
    let dir = Dir::new("templates");
    let home = dir.home();
    let from = dir.at("t.zip");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&from).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (name, text) in [
        ("All/Structure/Three.fdxt", "good"),
        ("All/Script/Play.fdxt", "good"),
        ("All/Script/Broken.fdxt", "bad"),
        ("All/../../../out.fdxt", "good"),
        ("__MACOSX/All/Script/._Play.fdxt", "good"),
        ("All/read me.txt", "good"),
    ] {
        z.start_file(name, o).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    assert_eq!(add_templates(&home, &from, |b| b == b"good").unwrap(), 3);
    assert_eq!(add_templates(&home, &from, |b| b == b"good").unwrap(), 3, "again: replaced, not doubled");
    let all = templates(&home);
    assert!(all.iter().all(|t| t.path.starts_with(home.templates())));
    let names: Vec<_> = all.iter().map(|t| (t.group.as_str(), t.name.as_str())).collect();
    assert_eq!(names, [("Script", "Play"), ("Structure", "Three"), ("", "out")]);
    remove_template(&home, &from).unwrap();
    assert!(from.exists(), "only its own files");
    remove_template(&home, &all[1].path).unwrap();
    assert_eq!(templates(&home).len(), 2);
}
