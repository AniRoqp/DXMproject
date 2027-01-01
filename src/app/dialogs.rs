// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Windows' own window for choosing a file, and what happens with the file.

use std::env;
use std::ptr::null;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

use super::questions::Ask;
use super::DxmApp;
use crate::auth;
use crate::layout::Block;
use crate::theme;
use crate::tray::wide_nul;
use crate::types::{Background, Msg};

/// What can be chosen: the title of the window, a word for the files, and their endings.
struct Kind {
    title: &'static str,
    word: &'static str,
    endings: &'static [&'static str],
}

const PICTURE: Kind = Kind { title: "Choose a picture", word: "Pictures", endings: &["png", "jpg", "jpeg", "webp", "bmp"] };
const PLACE: Kind = Kind { title: "Choose a place", word: "Roblox places", endings: &["rbxl", "rbxlx"] };

/// The longest path Windows knows.
const LONGEST: usize = 32_768;

pub(super) fn is_picture(path: &std::path::Path) -> bool {
    let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or_default();
    PICTURE.endings.iter().any(|known| known.eq_ignore_ascii_case(ending))
}

/// The list of kinds the way Windows wants it: pairs of a name and a pattern, each with a 0 at the
/// end, and one more 0 after the last.
fn filter(kind: &Kind) -> Vec<u16> {
    let pattern = kind.endings.iter().map(|ending| format!("*.{ending}")).collect::<Vec<_>>().join(";");
    wide_nul(&format!("{}\0{pattern}\0All Files\0*.*\0", kind.word))
}

/// Shows the window and waits for the user. `None`: they changed their mind.
fn choose(kind: &Kind, owner: isize) -> Option<String> {
    let (title, filter) = (wide_nul(kind.title), filter(kind));
    let mut file = vec![0_u16; LONGEST];
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as HWND,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: LONGEST as u32,
        lpstrInitialDir: null(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // Windows moves the whole program to the folder the file is in, whatever the flag says.
    let folder = env::current_dir();
    let chosen = unsafe { GetOpenFileNameW(&mut ask) } != 0;
    if !chosen {
        match unsafe { CommDlgExtendedError() } {
            0 => {}
            code => auth::log(&format!("[app] The window for choosing a file did not open: {code:#x}")),
        }
    }
    if let Ok(folder) = folder {
        let _ = env::set_current_dir(folder);
    }
    let end = file.iter().position(|unit| *unit == 0)?;
    String::from_utf16(&file[..end]).ok().filter(|path| chosen && !path.is_empty())
}

impl DxmApp {
    /// One window at a time. It belongs to ours, so that it can't open behind it.
    fn ask_for_file(&mut self, kind: &'static Kind, answer: impl FnOnce(Option<String>) -> Msg + Send + 'static) {
        let owner = unsafe { GetActiveWindow() } as isize;
        self.ask(Ask::Dialog, move || Ok(choose(kind, owner)), move |path| answer(path.ok().flatten()));
    }

    pub fn open_wallpaper_picker(&mut self) {
        self.ask_for_file(&PICTURE, Msg::WallpaperChosen);
    }

    /// For a picture on the home page.
    pub fn pick_picture(&mut self, block: u32) {
        // Without a file there is nothing to say about the block, only that the window is closed.
        self.ask_for_file(&PICTURE, move |path| {
            path.map_or(Msg::WallpaperChosen(None), |path| Msg::BlockPicture { block, path })
        });
    }

    pub(super) fn pick_place_file(&mut self) {
        self.ask_for_file(&PLACE, Msg::PlaceFileChosen);
    }

    pub(super) fn use_wallpaper(&mut self, path: String) {
        self.settings.style.back.shows = Background::Picture;
        self.settings.style.back.picture.clone_from(&path);
        self.save_settings();
        theme::apply_theme(&self.ctx, &self.settings.style);
        self.load_wallpaper();
    }

    /// The block may have been deleted while the window was open.
    pub(super) fn use_block_picture(&mut self, id: u32, path: String) {
        let block = self.settings.layout.home.iter_mut().find(|item| item.id == id);
        if let Some(Block::Picture { source, .. }) = block.map(|item| &mut item.block) {
            *source = path;
            self.save_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_filter_is_what_windows_wants() {
        let text = String::from_utf16(&filter(&PLACE)).unwrap();
        assert_eq!(text, "Roblox places\0*.rbxl;*.rbxlx\0All Files\0*.*\0\0");
    }

    #[test]
    fn pictures_are_known_by_their_ending() {
        for (name, is) in [("a.PNG", true), ("b.jpeg", true), ("c.gif", false), ("png", false), ("d.webp", true)] {
            assert_eq!(is_picture(Path::new(name)), is, "{name}");
        }
    }

    #[test]
    fn there_is_one_window_at_a_time() {
        let mut app = DxmApp::for_tests();
        assert_eq!(app.questions(DxmApp::open_wallpaper_picker), 1);
        assert_eq!(app.questions(|app| app.pick_picture(3)), 0);
        assert_eq!(app.questions(DxmApp::pick_place_file), 0);
        assert!(app.workshop.choosing);
        app.take_in(Msg::WallpaperChosen(None));
        assert_eq!(app.questions(|app| app.pick_picture(3)), 1);
    }

    #[test]
    fn a_picture_goes_into_its_block() {
        let mut app = DxmApp::for_tests();
        let id = app.settings.layout.add(Block::Picture { source: String::new(), height: 200 }).unwrap();
        app.take_in(Msg::BlockPicture { block: id, path: "C:\\a.png".into() });
        app.take_in(Msg::BlockPicture { block: id + 50, path: "C:\\b.png".into() });
        let item = app.settings.layout.home.iter().find(|item| item.id == id).unwrap();
        assert!(matches!(&item.block, Block::Picture { source, .. } if source == "C:\\a.png"));
    }
}
