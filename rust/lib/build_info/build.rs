use program_version::get_program_version;

fn main() {
    let git_describe = std::env::var("GIT_DESCRIBE").unwrap_or_else(|_| "unknown".to_owned());

    println!("cargo:rustc-env=GIT_DESCRIBE={}", git_describe);
    println!(
        "cargo:rustc-env=PROGRAM_VERSION={}",
        get_program_version(&git_describe)
    );
}
