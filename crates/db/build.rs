// `sqlx::migrate!` embeds `migrations/` at compile time; rebuild when a
// migration is added or changed.
//
// sccache (the rustc wrapper on dev machines) does not see files a proc
// macro reads, so it would hand back a crate with the old migrations. The
// fingerprint below goes into a file `lib.rs` includes, which sccache does
// hash, so any change to `migrations/` misses its cache.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=migrations");
    let mut files: Vec<_> = std::fs::read_dir("migrations")
        .expect("read migrations/")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    files.sort();
    // FNV-1a over every migration's name and contents.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for file in &files {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let contents = std::fs::read(file).unwrap_or_default();
        for byte in name.bytes().chain(contents) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    let code = format!(
        "/// Changes whenever `migrations/` does.\n#[allow(dead_code)]\nconst MIGRATIONS_FINGERPRINT: u64 = {hash:#x};\n"
    );
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(Path::new(&out).join("migrations_fingerprint.rs"), code)
        .expect("write the migrations fingerprint");
}
