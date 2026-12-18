fn main() {
    println!("cargo:rerun-if-changed=../velvet-native/assets/velvet.ico");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../velvet-native/assets/velvet.ico");
        res.set("ProductName", "Velvet Installer");
        res.set("FileDescription", "Velvet Cinema Installer");
        res.set("CompanyName", "Vyrde");
        res.set("LegalCopyright", "Copyright (c) 2026 Vyrde");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows installer resource: {err}");
        }
    }
}
