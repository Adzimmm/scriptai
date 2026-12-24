//! The icon and the version inside ScriptAI.exe.

fn main() {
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
