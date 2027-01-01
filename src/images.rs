// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Remote image pipeline: disk cache -> worker pool -> downscaled GPU texture.
//!
//! The stock egui loaders keep the encoded bytes, the decoded pixels *and* the texture of every
//! image alive, start one thread per request, and re-download everything on each launch. This
//! loader keeps only the texture, sized for where it is drawn, and serves repeat launches from disk.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::load::{LoadError, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::api::WEB;
use crate::auth::data_dir;

/// Mostly waiting: the CDN takes 0.4 to 1 s to answer, so throughput comes from asking in parallel.
const WORKERS: usize = 16;
const MAX_IMAGE_BYTES: u64 = 12 * 1024 * 1024;
const MAX_SOURCE_EDGE: u32 = 8192;
const DISK_BUDGET: u64 = 120 * 1024 * 1024;
const DISK_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
const DEFAULT_TEXTURE_BUDGET: usize = 96 * 1024 * 1024;
const RETRY_AFTER: Duration = Duration::from_secs(20);
const MAX_TRIES: u8 = 3;
/// Batches textures that finish close together into a single repaint.
const REPAINT_BATCH: Duration = Duration::from_millis(24);

/// Texture edge sizes, in physical pixels. Images are resampled to the first one that fits.
const BUCKETS: [u32; 6] = [48, 96, 192, 384, 640, 1024];

type Key = (String, u32);

enum Slot {
    Loading,
    Ready { handle: TextureHandle, bytes: usize },
    Failed { at: Instant },
}

struct Entry {
    slot: Slot,
    tries: u8,
    last_pass: u64,
}

struct State {
    entries: HashMap<Key, Entry>,
    /// Stack, not a queue: what the user scrolled to last is loaded first.
    pending: Vec<Key>,
    texture_bytes: usize,
    budget: usize,
    pass: u64,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone)]
pub struct RemoteImages(Arc<Shared>);

impl RemoteImages {
    pub fn install(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                entries: HashMap::new(),
                pending: Vec::new(),
                texture_bytes: 0,
                budget: DEFAULT_TEXTURE_BUDGET,
                pass: 0,
            }),
            wake: Condvar::new(),
        });
        for i in 0..WORKERS {
            let shared = Arc::clone(&shared);
            let ctx = ctx.clone();
            let _ = thread::Builder::new()
                .name(format!("img-{i}"))
                .spawn(move || worker(&shared, &ctx));
        }
        let images = Self(shared);
        ctx.add_texture_loader(Arc::new(images.clone()));
        images
    }

    /// Caps texture memory. Textures on screen are never dropped.
    pub fn set_budget_mb(&self, mb: usize) {
        let mut st = self.0.lock();
        st.budget = mb.max(16) * 1024 * 1024;
        evict(&mut st);
    }

    pub fn clear_unused(&self) {
        let mut st = self.0.lock();
        let budget = std::mem::replace(&mut st.budget, 0);
        evict(&mut st);
        st.budget = budget;
    }
}

impl TextureLoader for RemoteImages {
    fn id(&self) -> &str {
        concat!(module_path!(), "::RemoteImages")
    }

    fn load(
        &self,
        ctx: &egui::Context,
        uri: &str,
        _options: TextureOptions,
        hint: SizeHint,
    ) -> TextureLoadResult {
        if !uri.starts_with("https://") && !uri.starts_with("file://") {
            return Err(LoadError::NotSupported);
        }
        let pass = ctx.cumulative_pass_nr();
        let bucket = bucket_for(hint);
        let mut st = self.0.lock();
        st.pass = pass;

        let key = (uri.to_owned(), bucket);
        let queue = match st.entries.get_mut(&key) {
            Some(entry) => {
                entry.last_pass = pass;
                match &entry.slot {
                    Slot::Ready { handle, .. } => {
                        return Ok(TexturePoll::Ready {
                            texture: SizedTexture::from_handle(handle),
                        });
                    }
                    Slot::Loading => false,
                    Slot::Failed { at } => {
                        let wait = RETRY_AFTER.saturating_sub(at.elapsed());
                        if entry.tries >= MAX_TRIES || !wait.is_zero() {
                            // An idle window draws nothing, so without this no one would ask again.
                            if entry.tries < MAX_TRIES {
                                ctx.request_repaint_after(wait);
                            }
                            return Err(LoadError::Loading("image unavailable".to_owned()));
                        }
                        entry.slot = Slot::Loading;
                        true
                    }
                }
            }
            None => {
                st.entries.insert(
                    key.clone(),
                    Entry { slot: Slot::Loading, tries: 0, last_pass: pass },
                );
                true
            }
        };
        if queue {
            st.pending.push(key);
            self.0.wake.notify_one();
        }

        // Another size of the same picture may already be on the GPU: show it meanwhile.
        for b in BUCKETS {
            if let Some(entry) = st.entries.get_mut(&(uri.to_owned(), b)) {
                if let Slot::Ready { handle, .. } = &entry.slot {
                    let texture = SizedTexture::from_handle(handle);
                    entry.last_pass = pass;
                    return Ok(TexturePoll::Ready { texture });
                }
            }
        }
        Ok(TexturePoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        let mut st = self.0.lock();
        let mut freed = 0;
        st.entries.retain(|(u, _), e| {
            let keep = u != uri;
            if let (false, Slot::Ready { bytes, .. }) = (keep, &e.slot) {
                freed += *bytes;
            }
            keep
        });
        st.pending.retain(|(u, _)| u != uri);
        st.texture_bytes = st.texture_bytes.saturating_sub(freed);
    }

    fn forget_all(&self) {
        let mut st = self.0.lock();
        st.entries.clear();
        st.pending.clear();
        st.texture_bytes = 0;
    }

    fn byte_size(&self) -> usize {
        self.0.lock().texture_bytes
    }
}

fn bucket_for(hint: SizeHint) -> u32 {
    let edge = match hint {
        SizeHint::Size { width, height, .. } => width.max(height),
        SizeHint::Width(v) | SizeHint::Height(v) => v,
        SizeHint::Scale(_) => u32::MAX,
    };
    BUCKETS
        .into_iter()
        .find(|b| *b >= edge)
        .unwrap_or(BUCKETS[BUCKETS.len() - 1])
}

fn worker(shared: &Shared, ctx: &egui::Context) {
    loop {
        let key = {
            let mut st = shared.lock();
            loop {
                if let Some(key) = st.pending.pop() {
                    // Scrolled away before we got to it: forget it, it is asked for again if needed.
                    let newest = st.pass;
                    if st.entries.get(&key).is_some_and(|e| e.last_pass + 2 < newest) {
                        st.entries.remove(&key);
                        continue;
                    }
                    break key;
                }
                st = shared.wake.wait(st).unwrap_or_else(|e| e.into_inner());
            }
        };
        let decoded = fetch_bytes(&key.0).and_then(|bytes| decode(&bytes, key.1));
        // Upload before taking our lock, so the UI thread never waits on the GPU queue here.
        let slot = match decoded {
            Some(img) => {
                let bytes = img.width() * img.height() * 4;
                let handle = ctx.load_texture(key.0.as_str(), img, TextureOptions::LINEAR);
                Slot::Ready { handle, bytes }
            }
            None => Slot::Failed { at: Instant::now() },
        };
        {
            let mut st = shared.lock();
            let added = match &slot {
                Slot::Ready { bytes, .. } => *bytes,
                _ => 0,
            };
            // Gone means `forget` ran while we were loading: drop the result.
            if let Some(entry) = st.entries.get_mut(&key) {
                entry.tries = entry.tries.saturating_add(1);
                entry.slot = slot;
                st.texture_bytes += added;
                evict(&mut st);
            }
        }
        ctx.request_repaint_after(REPAINT_BATCH);
    }
}

fn evict(st: &mut State) {
    if st.texture_bytes <= st.budget {
        return;
    }
    let on_screen = st.pass.saturating_sub(2);
    let mut idle: Vec<(u64, Key)> = st
        .entries
        .iter()
        .filter(|(_, e)| matches!(e.slot, Slot::Ready { .. }) && e.last_pass < on_screen)
        .map(|(k, e)| (e.last_pass, k.clone()))
        .collect();
    idle.sort_unstable_by_key(|(pass, _)| *pass);
    for (_, key) in idle {
        if st.texture_bytes <= st.budget {
            break;
        }
        if let Some(Entry { slot: Slot::Ready { bytes, .. }, .. }) = st.entries.remove(&key) {
            st.texture_bytes = st.texture_bytes.saturating_sub(bytes);
        }
    }
}

fn decode(bytes: &[u8], bucket: u32) -> Option<ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_EDGE);
    limits.max_image_height = Some(MAX_SOURCE_EDGE);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    if img.width().max(img.height()) > bucket {
        // `thumbnail` box-filters, which is what keeps small avatars from shimmering.
        img = img.thumbnail(bucket, bucket);
    }
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    if let Some(path) = url.strip_prefix("file://") {
        let mut bytes = Vec::new();
        fs::File::open(path).ok()?.take(MAX_IMAGE_BYTES).read_to_end(&mut bytes).ok()?;
        return Some(bytes);
    }
    let cached = disk_path(url);
    if let Some(bytes) = cached.as_ref().and_then(|p| fs::read(p).ok()).filter(|b| !b.is_empty()) {
        return Some(bytes);
    }
    let resp = match WEB.get(url).call() {
        // No answer at all is worth a second go right away; a refusal is not.
        Err(ureq::Error::Transport(_)) => WEB.get(url).call().ok()?,
        other => other.ok()?,
    };
    let mut bytes = Vec::new();
    resp.into_reader().take(MAX_IMAGE_BYTES).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        return None;
    }
    if let Some(path) = cached {
        // Write-then-rename: a crash can't leave a truncated image behind.
        let tmp = path.with_extension(format!("{:?}.tmp", thread::current().id()).replace(['(', ')'], ""));
        if fs::write(&tmp, &bytes).is_err() && fs::create_dir_all(cache_dir()).is_ok() {
            let _ = fs::write(&tmp, &bytes);
        }
        if !tmp.exists() || fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
    Some(bytes)
}

fn cache_dir() -> PathBuf {
    data_dir().join("cache").join("img")
}

/// Only Roblox's CDN is cached on disk: its URLs are content-addressed, so they never go stale.
fn disk_path(url: &str) -> Option<PathBuf> {
    let host = url.strip_prefix("https://")?.split('/').next()?;
    if !host.ends_with(".rbxcdn.com") {
        return None;
    }
    Some(cache_dir().join(format!("{:016x}{:016x}", fnv1a(url, 0), fnv1a(url, 0x9e37_79b9_7f4a_7c15))))
}

pub fn fnv1a(s: &str, seed: u64) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325 ^ seed, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Creates the cache folder and trims it. Blocking: call it off the UI thread.
pub fn prune_disk_cache() {
    let dir = cache_dir();
    let _ = fs::create_dir_all(&dir);
    let Ok(read) = fs::read_dir(&dir) else { return };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, PathBuf)> = read
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut total = 0u64;
    for (modified, len, path) in files {
        total += len;
        let expired = now.duration_since(modified).is_ok_and(|age| age > DISK_MAX_AGE);
        if expired || total > DISK_BUDGET {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_smallest_bucket_that_fits() {
        let size = |w, h| SizeHint::Size { width: w, height: h, maintain_aspect_ratio: false };
        assert_eq!(bucket_for(size(28, 28)), 48);
        assert_eq!(bucket_for(size(280, 158)), 384);
        assert_eq!(bucket_for(size(5000, 10)), 1024);
        assert_eq!(bucket_for(SizeHint::default()), 1024);
    }

    #[test]
    fn only_content_addressed_cdn_urls_hit_the_disk() {
        assert!(disk_path("https://tr.rbxcdn.com/abc/150/150/Image/Png").is_some());
        assert!(disk_path("https://rbxcdn.com.evil.test/abc").is_none());
        assert!(disk_path("http://tr.rbxcdn.com/abc").is_none());
        assert_ne!(
            disk_path("https://tr.rbxcdn.com/a"),
            disk_path("https://tr.rbxcdn.com/b")
        );
    }

    #[test]
    fn decode_downscales_to_the_bucket_and_rejects_garbage() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(400, 200)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let img = decode(&png, 96).unwrap();
        assert_eq!(img.size, [96, 48]);
        assert!(decode(b"not an image", 96).is_none());
    }
}
