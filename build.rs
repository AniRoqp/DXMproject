// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

use std::env::{set_var, var};
use std::fs::{read, File};
use std::io::{self, Write};
use std::path::Path;

use flate2::{write::ZlibEncoder, Compression};
use winresource::WindowsResource;

const ICON: &str = "assets/icon.ico";
const CREDITS: &str = "THIRD-PARTY.txt";

fn main() {
    for file in [ICON, CREDITS] {
        println!("cargo:rerun-if-changed={file}");
    }
    pack_credits().expect("THIRD-PARTY.txt has to go into the program");
    if var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(why) = name_program()
    {
        println!("cargo:warning=DXMproject.exe gets no icon and no author: {why}");
    }
}

/// The terms of the libraries are half a megabyte of text, so the program carries them packed.
fn pack_credits() -> io::Result<()> {
    let to = Path::new(&var("OUT_DIR").unwrap_or_default()).join("third-party.z");
    let mut packed = ZlibEncoder::new(File::create(to)?, Compression::best());
    packed.write_all(&read(CREDITS)?)?;
    packed.finish().map(drop)
}

/// What Explorer, Task Manager and the file's Properties window show.
fn name_program() -> io::Result<()> {
    let mut about = WindowsResource::new();
    about.set_icon(ICON);
    for (what, text) in [
        ("ProductName", "DXMproject"),
        ("FileDescription", "DXMproject"),
        ("OriginalFilename", "DXMproject.exe"),
        ("CompanyName", "AniRoqp"),
        ("LegalCopyright", "© 2027 AniRoqp. May not be changed or passed on, see LICENSE."),
    ] {
        about.set(what, text);
    }
    // GNU's windres splits the include path at spaces, so a project folder like `My App` would lose
    // its icon. Start it in the folder and call that `.` instead.
    if var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu")
        && let Ok(here) = var("CARGO_MANIFEST_DIR")
    {
        about.set_toolkit_path(&here);
        // Nothing else runs in a build script that could be reading the environment.
        unsafe { set_var("CARGO_MANIFEST_DIR", ".") };
    }
    about.compile()
}
