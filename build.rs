fn main() {
    // Embed the exe icon on Windows. A missing resource compiler must not break the build.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/favicon.ico");
        res.set("ProductName", "ThermAPPtic Suit");
        res.set("FileDescription", "ThermAPPtic Suit");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
}
