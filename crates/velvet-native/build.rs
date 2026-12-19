fn read_env_value_from_dotenv(path: &std::path::Path, target_key: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() == target_key {
            let trimmed = v.trim().trim_matches('"').trim_matches('\'').trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/velvet.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");
    println!("cargo:rerun-if-env-changed=TMDB_API_KEY");

    let dotenv_path = std::path::Path::new("../../.env");
    if dotenv_path.exists() {
        println!("cargo:rerun-if-changed=../../.env");
    }

    let bundled_tmdb = std::env::var("TMDB_API_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| read_env_value_from_dotenv(dotenv_path, "TMDB_API_KEY"))
        .unwrap_or_default();
    println!("cargo:rustc-env=VELVET_BUNDLED_TMDB_KEY={bundled_tmdb}");

    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/velvet.ico");
        res.set("ProductName", "Velvet");
        res.set("FileDescription", "Velvet Cinema Desktop");
        res.set("CompanyName", "Vyrde");
        res.set("LegalCopyright", "Copyright (c) 2026 Vyrde");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows icon resource: {err}");
        }
    }
}
