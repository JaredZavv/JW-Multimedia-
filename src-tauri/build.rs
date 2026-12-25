use std::path::Path;
use std::process::Command;

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap_or(manifest_dir);
    println!("cargo:rerun-if-changed={}", repo_root.join(".git/HEAD").display());
    println!(
        "cargo:rerun-if-changed={}",
        repo_root.join(".git/refs/heads/main").display()
    );
    let commit = Command::new("git")
        .args(["-C"])
        .arg(repo_root)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=JWM_BUILD_COMMIT={commit}");
    tauri_build::build()
}
