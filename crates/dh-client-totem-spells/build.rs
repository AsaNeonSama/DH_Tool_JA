use std::env;
use std::error::Error;

/// Embeds Windows PE version metadata into `dh_client_totem_spells.dll`.
fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources()?;
    }

    Ok(())
}

/// Compiles Windows version metadata into the DLL resource section.
#[cfg(windows)]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    let mut res: winresource::WindowsResource = winresource::WindowsResource::new();
    res.set("ProductName", "DH_Tool_JA");
    res.set(
        "FileDescription",
        "Dread Hunger Client Custom Totem Spells Companion DLL",
    );
    res.set("CompanyName", "アサネオン / Build With Antigravity");
    res.set("LegalCopyright", "アサネオン / Build With Antigravity");
    res.set("OriginalFilename", "dh_client_totem_spells.dll");
    res.set("InternalName", "dh_client_totem_spells");
    let pkg_version: &str = env!("CARGO_PKG_VERSION");
    let pe_version: String = format!("{pkg_version}.0");
    res.set("FileVersion", &pe_version);
    res.set("ProductVersion", &pe_version);
    res.compile()?;
    Ok(())
}

/// No-op Windows resource embedder stub for non-Windows hosts.
#[cfg(not(windows))]
fn embed_windows_resources() -> Result<(), Box<dyn Error>> {
    Ok(())
}
