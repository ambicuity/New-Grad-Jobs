// Discover Markdown at compile time so the native CLI can run outside the checkout.
use std::{env, fmt::Write, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return Ok(());
    }
    let mut source = String::new();
    for dir in ["guides", "legal"] {
        let root = PathBuf::from("../site/content").join(dir);
        println!("cargo:rerun-if-changed={}", root.display());
        let mut files = fs::read_dir(root)?
            .map(|e| e.map(|f| f.path()))
            .collect::<io::Result<Vec<_>>>()?;
        files.sort();
        writeln!(source, "const {}: &[(&str,&str)] = &[", dir.to_uppercase()).unwrap();
        for file in files {
            if file.extension().is_none_or(|ext| ext != "md") {
                continue;
            }
            let slug = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if slug.split('-').any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            }) {
                return Err(io::Error::other(format!(
                    "Invalid content slug in {}",
                    file.display()
                )));
            }
            writeln!(source,r#"("{slug}",include_str!(concat!(env!("CARGO_MANIFEST_DIR"),"/../site/content/{dir}/{slug}.md"))),"#).unwrap();
        }
        source.push_str("];\n");
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("content.rs"),
        source,
    )
}
