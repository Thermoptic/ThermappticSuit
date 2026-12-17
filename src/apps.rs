/// The programs listed on https://thermoptic.github.io, in the same order.
pub struct AppDef {
    /// Display name and folder name under ThermappticSuit/.
    pub name: &'static str,
    /// GitHub "owner/repo".
    pub repo: &'static str,
    pub slogan: &'static str,
    pub desc: &'static str,
    pub icon: &'static [u8],
    /// Pixel-art icon: draw with nearest-neighbour scaling (`.px` on the site).
    pub pixel: bool,
    /// Lower-case hints used to pick the right exe after unpacking.
    pub exe_hints: &'static [&'static str],
}

pub const APPS: &[AppDef] = &[
    AppDef {
        name: "TheLastFolder",
        repo: "Thermoptic/TheLastFolder",
        slogan: "# Open and Save As dialogs jump to the folder you just left.",
        desc: "# Tiny tray tool, no hotkey, no overlay, no network.",
        icon: include_bytes!("../assets/icon-thelastfolder.png"),
        pixel: false,
        exe_hints: &["thelastfolder"],
    },
    AppDef {
        name: "HotlineDirectory",
        repo: "Thermoptic/HotlineDirectory",
        slogan: "# Your folder shortcuts, one middle-click away.",
        desc: "# Total Commander's Ctrl+D hotlist, available everywhere.",
        icon: include_bytes!("../assets/icon-hotlinedirectory.png"),
        pixel: true,
        exe_hints: &["hotlinedirectory"],
    },
    AppDef {
        name: "Hide-Icons-Plus",
        repo: "Thermoptic/Hide-Icons-Plus",
        slogan: "# Hide your desktop icons with one click.",
        desc: "# Tray app with hotkey, hide on exec and countdown timer.",
        icon: include_bytes!("../assets/icon-hide-icons-plus.png"),
        pixel: true,
        exe_hints: &["hideicons", "hide-icons"],
    },
    AppDef {
        name: "tr3wave",
        repo: "Thermoptic/tr3wave",
        slogan: "# Folder-first music, no library to scan.",
        desc: "# Simple folder-first music player written in Rust.",
        icon: include_bytes!("../assets/icon-tr3wave.png"),
        pixel: true,
        exe_hints: &["tr3wave"],
    },
    AppDef {
        name: "TidyTiles",
        repo: "Thermoptic/TidyTiles",
        slogan: "# Shift-drag windows into your own zones.",
        desc: "# Portable window-zone manager, a fork of FancyZones.",
        icon: include_bytes!("../assets/icon-tidytiles.png"),
        pixel: true,
        exe_hints: &["tidytiles"],
    },
];
