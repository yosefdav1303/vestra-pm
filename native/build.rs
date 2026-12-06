fn main() {
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../src-tauri/icons/icon.ico");
        resource.set("ProductName", "Vestra");
        resource.set("FileDescription", "Vestra");
        resource.compile().expect("Windows resources");
    }
}
