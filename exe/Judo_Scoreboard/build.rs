fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/img/KJV_RVO_Logo.ico");
        res.compile().expect("Failed to compile Windows resources");
    }

    slint_build::compile("ui/scoreboard.slint").expect("Slint build failed");
}