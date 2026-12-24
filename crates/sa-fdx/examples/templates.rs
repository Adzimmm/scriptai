//! What ScriptAI makes of Final Draft templates: `cargo run -p sa-fdx --example templates <files>`.
fn main() {
    for f in std::env::args().skip(1) {
        let name = std::path::Path::new(&f).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let bytes = std::fs::read(&f).unwrap_or_default();
        match sa_fdx::read_template(&bytes, "u") {
            Ok(p) => {
                let words: usize = p.paras.iter().map(|p| p.text.split_whitespace().count()).sum();
                let acts: Vec<_> = p.side.acts.iter().map(|a| format!("{} {}", a.name, a.pages)).collect();
                let back = sa_fdx::write(&p, &Default::default());
                let again = sa_fdx::read(back.as_bytes(), "u").map(|q| q.paras.len());
                println!(
                    "{name}: {} paragraphs, {words} words, {} cards, acts {acts:?}, back {again:?}",
                    p.paras.len(),
                    p.side.cards.len()
                );
            }
            Err(e) => println!("{name}: ERROR {e}"),
        }
    }
}
