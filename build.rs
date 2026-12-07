fn main() {
    for name in [
        "APROJECT_DISTRIBUTION_PUBLIC_KEY",
        "TAURI_UPDATER_PUBLIC_KEY",
        "TAURI_UPDATER_ENDPOINT",
    ] {
        println!("cargo:rerun-if-env-changed={name}");

        let value = std::env::var(name).unwrap_or_default();
        println!("cargo:rustc-env={name}={value}");
    }

    tauri_build::build()
}
