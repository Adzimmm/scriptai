//! Writes the sample script to a file, for trying the app: `cargo run -p sa-session --example sample -- a.scriptai`.
fn main() {
    let path = std::env::args().nth(1).expect("a path");
    let mut s = sa_session::Session::sample();
    s.save_as(path.into());
    s.finish_saving().expect("saved");
}
