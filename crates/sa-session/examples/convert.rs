//! `convert in.fountain out.scriptai` (writes .pdf, .fdx, .docx and .xlsx beside it), and `convert --long 120 out.scriptai`: files for trying the app.
use sa_session::{ExportJob, Format, Session};
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    // `convert --set folder`: the app's own templates as PDF and FDX, in both languages
    if a[1] == "--set" {
        for malay in [false, true] {
            for t in sa_session::template_set(malay) {
                let mut s = Session::from_file_template(&t.path, malay, "Writer", false).expect("one of the set");
                for f in [Format::Pdf, Format::Fdx] {
                    let out = PathBuf::from(&a[2]).join(format!("{} {malay}.{}", t.name, f.extension()));
                    s.export(&ExportJob::new(f), &out, true).expect("export");
                }
            }
        }
        return;
    }
    let text = if a[1] == "--long" {
        let one = "INT. ROOM 1 - NIGHT\n\nRain hammers the windows. AINA pours oil into an old lantern. Her hands shake.\n\nAINA\nThey said that last year. And the year before. Every year somebody comes with a clipboard.\n\nPAK MAN\n(without turning)\nNot yet. She is just tired.\n\n";
        let pages: usize = a[2].parse().expect("pages");
        (0..pages * 3).map(|n| one.replace("ROOM 1", &format!("ROOM {n}"))).collect()
    } else {
        std::fs::read_to_string(&a[1]).expect("read")
    };
    let mut s = Session::from_project(sa_text::read_fountain(&text, &Session::new_uid()));
    let out = PathBuf::from(a.last().expect("out"));
    for f in [Format::Pdf, Format::Fdx, Format::Docx, Format::Xlsx] {
        s.export(&ExportJob::new(f), &out.with_extension(f.extension()), true).expect("export");
    }
    s.save_as(out);
    s.finish_saving().expect("save");
    println!("{} pages", s.layout().pages.len());
}
