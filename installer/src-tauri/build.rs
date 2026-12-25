use sha2::{Digest, Sha256};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn main() {
    println!("cargo:rerun-if-env-changed=SNAPCLIP_PAYLOAD_ZIP");
    let payload_path = env::var("SNAPCLIP_PAYLOAD_ZIP").ok().map(PathBuf::from);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let meta_path = out_dir.join("payload_meta.rs");

    if let Some(payload_path) = payload_path {
        println!("cargo:rerun-if-changed={}", payload_path.display());
        assert!(
            payload_path.is_file(),
            "SNAPCLIP_PAYLOAD_ZIP points to a file that does not exist: {}",
            payload_path.display()
        );
        let bytes = fs::read(&payload_path).expect("failed to read payload zip");
        let digest = Sha256::digest(&bytes);
        let sha_hex = hex_lower(&digest);
        let abs = fs::canonicalize(&payload_path).unwrap_or(payload_path);
        let escaped = abs.to_string_lossy().replace('\\', "\\\\");
        let code = format!(
            "pub const EXPECTED_PAYLOAD_SHA256: &str = \"{}\";\npub const EMBEDDED_PAYLOAD: &[u8] = include_bytes!(\"{}\");\n",
            sha_hex, escaped
        );
        fs::write(&meta_path, code).expect("failed to write payload_meta.rs");
    } else {
        assert!(
            env::var("PROFILE").as_deref() != Ok("release"),
            "Set SNAPCLIP_PAYLOAD_ZIP to the zip with snapclip.exe before building the setup"
        );
        let empty_digest = hex_lower(&Sha256::digest(b""));
        let code = format!(
            "pub const EXPECTED_PAYLOAD_SHA256: &str = \"{}\";\npub const EMBEDDED_PAYLOAD: &[u8] = &[];\n",
            empty_digest
        );
        fs::write(&meta_path, code).expect("failed to write fallback payload_meta.rs");
    }

    if Path::new("tauri.conf.json").is_file() {
        tauri_build::build();
    }
}
