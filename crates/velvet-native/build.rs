fn main() {
    println!("cargo:rerun-if-changed=assets/velvet.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/velvet.ico");
        res.set("ProductName", "Velvet");
        res.set("FileDescription", "Velvet Cinema Desktop");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon resource: {err}");
        }
    }
}
