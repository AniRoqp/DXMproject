// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Downloads a new program file, and lets it through only when it is exactly the one that was
//! published.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Security::Cryptography::{
    BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash, BCryptHashData, BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE,
};

use super::{agent, RELEASES_REPO};

/// Smaller than any real build; an error page would be.
const SMALLEST: u64 = 64 * 1024;

/// Where a program file is, and what it has to turn out to be.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub url: String,
    /// In bytes, and 0 if nobody said. Only for showing progress, until the server says more.
    pub size: u64,
    /// 64 hex digits, or empty when GitHub gave none. Then the file is refused.
    pub sha256: String,
}

/// How far a download is, for others to look at while it runs.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    pub fn of(total: u64) -> Self {
        Self { done: AtomicU64::new(0), total: AtomicU64::new(total) }
    }

    /// Bytes that are there, and bytes in all. 0 in all is unknown.
    pub fn now(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
}

/// Loads the file to `to` and checks it. `go_on` is asked between two pieces. On any failure
/// nothing stays at `to`.
///
/// As long as the returned file is open, no other program can change or delete it.
pub(super) fn fetch(what: &Source, to: &Path, progress: &Progress, go_on: impl FnMut() -> bool) -> Result<File, String> {
    progress.done.store(0, Ordering::Relaxed);
    progress.total.store(what.size, Ordering::Relaxed);
    if !is_ours(RELEASES_REPO, &what.url) {
        return Err("This update does not come from DXMproject's own releases, so it was not downloaded.".into());
    }
    if !is_sha256(&what.sha256) {
        return Err("GitHub gave no checksum for this release, so it can't be checked. Please download it by hand.".into());
    }
    let answer = agent(10, 60).get(&what.url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("GitHub did not hand out the file (error {code}). Please try again later."),
        ureq::Error::Transport(_) => "GitHub could not be reached. Please check your connection.".into(),
    })?;
    if let Some(size) = answer.header("Content-Length").and_then(|s| s.parse().ok()).filter(|s| *s > 0) {
        progress.total.store(size, Ordering::Relaxed);
    }
    receive(answer.into_reader(), &what.sha256, to, &progress.done, go_on)
}

/// Whether an address is a file in one of our releases: the usual start, then a tag and a file name
/// out of plain characters. Anything that could lead elsewhere, such as `..` or `%2e`, is refused.
fn is_ours(repo: Option<&str>, url: &str) -> bool {
    let plain = |part: &str| {
        let usual = |c: char| c.is_ascii_alphanumeric() || "._-+".contains(c);
        part.contains(|c: char| c.is_ascii_alphanumeric()) && part.chars().all(usual) && !part.contains("..")
    };
    repo.and_then(|repo| url.strip_prefix(&format!("https://github.com/{repo}/releases/download/")))
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(tag, file)| plain(tag) && plain(file))
}

pub(super) fn is_sha256(hex: &str) -> bool {
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn receive(from: impl Read, sha256: &str, to: &Path, done: &AtomicU64, go_on: impl FnMut() -> bool) -> Result<File, String> {
    // Others may read it, but not touch it: a second DXMproject tidies this folder when it starts.
    const SHARE_READ: u32 = 1;
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).share_mode(SHARE_READ).open(to).map_err(|_| {
        let folder = to.parent().unwrap_or(to).display();
        format!("DXMproject may not write to {folder}. Move it to a folder of your own, or download the update by hand.")
    })?;
    match copy_checked(from, sha256, &mut file, done, go_on) {
        Ok(()) => Ok(file),
        Err(e) => {
            drop(file);
            let _ = fs::remove_file(to);
            Err(e)
        }
    }
}

fn copy_checked(
    mut from: impl Read,
    sha256: &str,
    to: &mut File,
    done: &AtomicU64,
    mut go_on: impl FnMut() -> bool,
) -> Result<(), String> {
    let unsaved = |e: std::io::Error| format!("The update could not be saved: {e}");
    let mut hash = Sha256::new()?;
    let mut start: Vec<u8> = Vec::new();
    let mut size = 0;
    let mut piece = vec![0; 64 * 1024];
    loop {
        if !go_on() {
            return Err("The download was stopped.".into());
        }
        let got = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => &piece[..n],
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err("The connection broke off during the download. Please try again.".into()),
        };
        to.write_all(got).map_err(unsaved)?;
        hash.add(got)?;
        start.extend(got.iter().take(2 - start.len()));
        size += got.len() as u64;
        done.store(size, Ordering::Relaxed);
    }
    if size < SMALLEST || start != *b"MZ" {
        return Err("What GitHub sent is not a Windows program, so nothing was installed.".into());
    }
    if hash.finish()? != sha256.to_ascii_lowercase() {
        return Err("The download was damaged or changed on the way, so nothing was installed.".into());
    }
    // Windows may remember the new name of a file before its content. After a power cut that would
    // leave a program full of zeros.
    to.sync_all().map_err(unsaved)
}

/// SHA-256 as Windows computes it.
struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
    fn new() -> Result<Self, String> {
        let mut handle = null_mut();
        // SAFETY: without a buffer of ours Windows allocates the object itself; `drop` frees it.
        let status = unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, null_mut(), 0, null(), 0, 0) };
        worked(status).map(|()| Self(handle))
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), String> {
        let len = u32::try_from(bytes.len()).map_err(|e| e.to_string())?;
        // SAFETY: the handle is live and `bytes` is readable for `len` bytes.
        worked(unsafe { BCryptHashData(self.0, bytes.as_ptr(), len, 0) })
    }

    fn finish(self) -> Result<String, String> {
        let mut out = [0u8; 32];
        // SAFETY: a SHA-256 is exactly 32 bytes long.
        worked(unsafe { BCryptFinishHash(self.0, out.as_mut_ptr(), 32, 0) })?;
        Ok(out.iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and not used after this.
        unsafe { BCryptDestroyHash(self.0) };
    }
}

fn worked(status: i32) -> Result<(), String> {
    if status >= 0 { Ok(()) } else { Err(format!("Windows could not check the download ({status:#010x}).")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::test_folder;

    fn sha(parts: &[&[u8]]) -> String {
        let mut hash = Sha256::new().unwrap();
        parts.iter().for_each(|p| hash.add(p).unwrap());
        hash.finish().unwrap()
    }

    #[test]
    fn checksums_do_not_depend_on_the_pieces() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha(&[b"a", b"bc"]), abc);
        assert_eq!(sha(&[b"abc"]), abc);
    }

    #[test]
    fn only_plain_addresses_in_our_own_releases_pass() {
        let ours = |url: &str| is_ours(Some("AniRoqp/DXMproject"), url);
        let good = "https://github.com/AniRoqp/DXMproject/releases/download/v1.0.0/DXMproject.exe";
        assert!(ours(good));
        assert!(!is_ours(None, good));
        for bad in [
            "https://github.com/someone-else/DXMproject/releases/download/v1/x.exe",
            "https://github.com/AniRoqp/DXMproject-evil/releases/download/v1/x.exe",
            "https://github.com.evil.test/AniRoqp/DXMproject/releases/download/v1/x.exe",
            "https://github.com/aniroqp/dxmproject/releases/download/v1/x.exe",
            "http://github.com/AniRoqp/DXMproject/releases/download/v1/x.exe",
            " https://github.com/AniRoqp/DXMproject/releases/download/v1/x.exe",
            "",
        ] {
            assert!(!ours(bad), "{bad}");
        }
        for rest in [
            "../../../../evil/x/releases/download/v1/x.exe",
            "../x.exe",
            "./x.exe",
            "v1/..",
            "v1/..x.exe",
            "%2e%2e/x.exe",
            "%2E./x.exe",
            r"v1\..\x.exe",
            r"v1/..\x.exe",
            "v1/a/x.exe",
            "v1//x.exe",
            "/x.exe",
            "v1/",
            "x.exe",
            "v1/x.exe?a=b",
            "v1/x.exe#a",
            "v1@evil.test/x.exe",
            "v1/x y.exe",
            "v1/x\n.exe",
            "v1/ไทย.exe",
        ] {
            assert!(!ours(&format!("https://github.com/AniRoqp/DXMproject/releases/download/{rest}")), "{rest}");
        }
    }

    #[test]
    fn nothing_is_asked_without_a_good_address_and_checksum() {
        let dir = test_folder("refused");
        let to = dir.join("p.exe.new");
        let progress = Progress { done: AtomicU64::new(5), total: AtomicU64::new(5) };
        let good = "https://github.com/AniRoqp/DXMproject/releases/download/v1.0.0/DXMproject.exe";
        let ask = |url: &str, sha256: &str| {
            let what = Source { url: url.to_owned(), size: 9, sha256: sha256.to_owned() };
            fetch(&what, &to, &progress, || true).unwrap_err()
        };
        assert!(ask("https://example.com/x.exe", &"a".repeat(64)).contains("own releases"));
        for sha256 in ["", "abc", &"x".repeat(64)] {
            assert!(ask(good, sha256).contains("checksum"));
        }
        assert_eq!(progress.now(), (0, 9));
        assert!(!to.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// Hands out its content in odd pieces, the way a connection does.
    struct Drops<'a>(&'a [u8], usize);

    impl Read for Drops<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = self.1.min(buf.len());
            self.0.read(&mut buf[..n])
        }
    }

    #[test]
    fn a_good_file_stays_and_is_protected() {
        let dir = test_folder("good");
        let to = dir.join("p.exe.new");
        fs::write(&to, b"left over").unwrap();
        let body = [b"MZ".as_slice(), &[7; 70_000]].concat();
        let done = AtomicU64::new(0);
        let file = receive(Drops(&body, 1), &sha(&[&body]).to_uppercase(), &to, &done, || true).unwrap();
        assert_eq!(done.into_inner(), body.len() as u64);
        assert!(fs::remove_file(&to).is_err(), "a second DXMproject can't tidy it away");
        drop(file);
        assert!(fs::read(&to).unwrap() == body);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_stays_of_a_bad_file() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(ErrorKind::TimedOut.into())
            }
        }
        let dir = test_folder("bad");
        let to = dir.join("p.exe.new");
        let program = [b"MZ".as_slice(), &[7; 200_000]].concat();
        let text = vec![b'x'; 200_000];
        let mut pieces = 0;
        let mut stop = || {
            pieces += 1;
            pieces < 3
        };
        let try_out = |from: &mut dyn Read, sha256: &str, go_on: &mut dyn FnMut() -> bool, says: &str| {
            let e = receive(from, sha256, &to, &AtomicU64::new(0), go_on).unwrap_err();
            assert!(e.contains(says), "{e}");
            assert!(!to.exists(), "{says}");
        };
        let good = sha(&[&program]);
        try_out(&mut &program[..], &"0".repeat(64), &mut || true, "damaged");
        try_out(&mut &program[..], "", &mut || true, "damaged");
        try_out(&mut &program[..60_000], &sha(&[&program[..60_000]]), &mut || true, "not a Windows program");
        try_out(&mut &text[..], &sha(&[&text]), &mut || true, "not a Windows program");
        try_out(&mut (&program[..100_000]).chain(Broken), &good, &mut || true, "broke off");
        try_out(&mut &program[..], &good, &mut stop, "stopped");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_named() {
        let dir = test_folder("gone");
        let e = receive(&b""[..], "", &dir.join("missing").join("p.new"), &AtomicU64::new(0), || true).unwrap_err();
        assert!(e.contains("missing"), "{e}");
        fs::remove_dir_all(dir).unwrap();
    }
}
