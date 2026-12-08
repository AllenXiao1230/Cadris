fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let cc = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
        if let Ok(output) = std::process::Command::new(cc)
            .arg("--print-search-dirs")
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(bases) = stdout
                .lines()
                .find_map(|line| line.strip_prefix("libraries: ="))
            {
                let mut found = false;
                for base in bases.split(':').filter(|entry| !entry.is_empty()) {
                    let darwin_dir = std::path::Path::new(base).join("lib/darwin");
                    if darwin_dir.is_dir() {
                        println!("cargo:rustc-link-search={}", darwin_dir.display());
                        found = true;
                    }
                }
                if found {
                    println!("cargo:rustc-link-lib=clang_rt.osx");
                }
            }
        }
    }
    tauri_build::build()
}
