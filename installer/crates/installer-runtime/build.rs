fn main() {
    println!("cargo:rerun-if-env-changed=SETUP_ICON");
    println!("cargo:rerun-if-env-changed=SETUP_PRODUCT");
    println!("cargo:rerun-if-env-changed=SETUP_VERSION");
    let mut r = winresource::WindowsResource::new();
    r.set("FileDescription", "Application setup")
        .set("ProductName", "Offline setup")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security></trustInfo>
    <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
    </windowsSettings></application>
    </assembly>"#,
        );
    if let Ok(path) = std::env::var("SETUP_ICON") {
        println!("cargo:rerun-if-changed={path}");
        r.set_icon(&path);
    }
    if let Ok(product) = std::env::var("SETUP_PRODUCT") {
        r.set("ProductName", &product)
            .set("FileDescription", &format!("{product} Setup"));
    }
    if let Ok(version) = std::env::var("SETUP_VERSION") {
        r.set("ProductVersion", &version);
    }
    r.compile().expect("Compile setup resources");
}
