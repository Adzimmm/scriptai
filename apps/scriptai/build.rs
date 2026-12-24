//! The icon and the version inside ScriptAI.exe.

fn main() {
    // built on a Mac: tools/make_windows.sh has made them already
    println!("cargo:rerun-if-env-changed=SCRIPTAI_RES");
    if let Ok(r) = std::env::var("SCRIPTAI_RES") {
        println!("cargo:rustc-link-arg-bins={r}");
    }
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../../tools/brand/ScriptAI.ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../../tools/brand/ScriptAI.ico").set("ProductName", "ScriptAI").set("FileDescription", "ScriptAI");
        if let Err(e) = r.compile() {
            println!("cargo:warning=no icon in the program: {e}");
        }
    }
}
