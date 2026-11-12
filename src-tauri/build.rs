fn main() {
    // Manifest Common Controls v6 dipasang sendiri di bawah (lihat komentar),
    // jadi build default tauri-build dimatikan agar tidak ada manifest ganda.
    let attributes = tauri_build::Attributes::new()
        .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
    tauri_build::try_build(attributes).expect("gagal menyiapkan build Tauri");

    // `tauri-build` hanya menempelkan resource ke target bin, bukan ke binary
    // unit-test. Padahal wry mengimpor `TaskDialogIndirect` dari Common
    // Controls v6, jadi tanpa manifest v6 Windows gagal memuat binary test
    // dengan STATUS_ENTRYPOINT_NOT_FOUND.
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
        let manifest_path = std::path::Path::new(&out_dir).join("vestra-app-manifest.xml");
        std::fs::write(&manifest_path, include_str!("windows-app-manifest.xml"))
            .expect("tulis manifest");

        let rc_path = std::path::Path::new(&out_dir).join("vestra-app-manifest.rc");
        // Backslash adalah karakter escape di file .rc, jadi harus digandakan.
        let manifest_rc_path = manifest_path.display().to_string().replace('\\', "\\\\");
        std::fs::write(&rc_path, format!("1 24 \"{manifest_rc_path}\"\n"))
            .expect("tulis resource script");

        // Dipasang untuk semua target (bin dan test), bukan hanya bin.
        embed_resource::compile_for_everything(&rc_path, embed_resource::NONE)
            .manifest_required()
            .expect("gagal menempelkan manifest");
    }
}
