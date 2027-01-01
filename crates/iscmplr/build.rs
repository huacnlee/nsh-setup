//! Links the resources of the compiler DLL.

use setup_resources::Resources;

fn main() {
    let version = env!("CARGO_PKG_VERSION");
    Resources::new()
        .version_with_texts(
            // Programs that read the version of the compiler want the one that it is compatible with.
            [7, 2, 0, 1],
            &[
                (
                    "FileDescription",
                    "Compiler library, compatible with Inno Setup 7.2.0",
                ),
                ("FileVersion", version),
                ("OriginalFilename", "ISCmplr.dll"),
                ("ProductName", "NSH Setup"),
                ("ProductVersion", version),
            ],
        )
        .link_library();
}
