fn main() {
    // sqlx::migrate! embeds the directory at compile time. Track new files too.
    println!("cargo:rerun-if-changed=migrations");
}
