fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=ui.rc");
        println!("cargo:rerun-if-changed=..\\..\\core\\icons\\icon.ico");
    }

    built::write_built_file().expect("Failed to acquire build-time information");

    #[cfg(windows)]
    {
        // GPUI embeds the application manifest. Only add the icon here.
        embed_resource::compile("ui.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to compile ui resources");
    }
}
