fn main() {
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../src-tauri/icons/icon.ico");
        resource.set("ProductName", "Vestra");
        resource.set("FileDescription", "Vestra");
        // Windows fixed fields are four numeric 16-bit parts; keep the actual RC
        // SemVer in the string table rather than treating it as a stable package.
        if env!("CARGO_PKG_VERSION") == "0.12.0-rc.1" {
            use winresource::VersionInfo;
            let numeric = (12u64 << 32) | 1;
            resource.set_version_info(VersionInfo::FILEVERSION, numeric);
            resource.set_version_info(VersionInfo::PRODUCTVERSION, numeric);
            resource.set_version_info(VersionInfo::FILEFLAGS, VersionInfo::VS_FF_PRERELEASE);
            resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
            resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        }
        // Declared here so Windows never scales the window as a bitmap, whatever runs first.
        resource.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
</windowsSettings></application>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
</application></compatibility>
</assembly>"#,
        );
        resource.compile().expect("Windows resources");
    }
}
