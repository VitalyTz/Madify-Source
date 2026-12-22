fn main() {
    // Client ID Google (opsional) ditanam bila google.json ada di folder ini.
    println!("cargo:rerun-if-changed=google.json");
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("google.json");
    std::fs::write(out, std::fs::read("google.json").unwrap_or_default()).unwrap();
    println!("cargo:rerun-if-changed=assets/madify.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/madify.ico");
    res.set("ProductName", "Madify");
    res.set("FileDescription", "Madify Browser");
    res.compile().expect("gagal menanam ikon ke exe");
}
