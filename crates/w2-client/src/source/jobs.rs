//! One-job cancellation and bounded, content-addressed decoded previews.
use super::*;
use crate::StringErr;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(test)]
struct ReadPause {
    started: mpsc::SyncSender<()>,
    gate: mpsc::Receiver<()>,
}

pub const MAX_CACHED_PREVIEWS: usize = 4;
pub const MAX_CACHED_PREVIEW_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Default)]
pub(super) struct JobContext {
    cancelled: Arc<AtomicBool>,
    cache: Arc<Mutex<PreviewCache>>,
    #[cfg(test)]
    read_pause: Arc<Mutex<Option<ReadPause>>>,
}

#[derive(Default)]
pub(super) struct CancellationOwner(Arc<AtomicBool>);
impl Drop for CancellationOwner {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl JobContext {
    pub fn owner(&self) -> CancellationOwner {
        CancellationOwner(Arc::clone(&self.cancelled))
    }
    pub fn next(&self) -> Self {
        Self {
            cancelled: Arc::default(),
            cache: Arc::clone(&self.cache),
            #[cfg(test)]
            read_pause: Arc::clone(&self.read_pause),
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn checkpoint(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Acquire) {
            Err("Loading cancelled. Previous resources retained.".to_owned())
        } else {
            Ok(())
        }
    }

    fn after_read(&self) -> Result<(), String> {
        #[cfg(test)]
        if let Some(ReadPause { started, gate }) = self.read_pause.lock().unwrap().take() {
            started
                .send(())
                .map_err(|_| "Decode test checkpoint receiver closed.")?;
            gate.recv_timeout(std::time::Duration::from_secs(5))
                .map_err(|_| "Decode test checkpoint timed out.")?;
        }
        self.checkpoint()
    }
    pub fn clear_cache(&self) {
        self.cache
            .lock()
            .expect("preview cache lock")
            .entries
            .clear();
    }
    pub fn cache_usage(&self) -> (usize, usize) {
        let cache = self.cache.lock().expect("preview cache lock");
        (
            cache.entries.len(),
            cache.entries.iter().map(|entry| entry.1).sum(),
        )
    }
}

#[derive(Default)]
struct PreviewCache {
    entries: VecDeque<(ResourcePreview, usize)>,
}

fn copy_preview(value: &ResourcePreview) -> ResourcePreview {
    ResourcePreview {
        identity: value.identity.clone(),
        selected_archive_entry: value.selected_archive_entry.clone(),
        image: value
            .image
            .as_ref()
            .map(|image| crate::preview::PreviewImage {
                width: image.width,
                height: image.height,
                rgba: image.rgba.clone(),
                label: image.label.clone(),
            }),
        summary: value.summary.clone(),
        archive_entries: value.archive_entries.clone(),
        archive_entry_count: value.archive_entry_count,
        landscape_slots: value.landscape_slots,
        sprite_info: value.sprite_info,
    }
}

fn weight(value: &ResourcePreview) -> usize {
    value
        .image
        .as_ref()
        .map_or(0, |image| image.rgba.len() + image.label.len())
        + value.summary.len()
        + value.archive_entries.iter().map(String::len).sum::<usize>()
        + value
            .selected_archive_entry
            .as_ref()
            .map_or(0, |entry| entry.len())
        + std::mem::size_of::<ResourcePreview>()
}

impl PreviewCache {
    fn get(&mut self, key: &PreviewResourceIdentity) -> Option<ResourcePreview> {
        let index = self
            .entries
            .iter()
            .position(|(value, _)| value.identity.as_deref() == Some(key))?;
        let entry = self.entries.remove(index)?;
        let copy = copy_preview(&entry.0);
        self.entries.push_back(entry);
        Some(copy)
    }
    fn insert(&mut self, value: &ResourcePreview) {
        let bytes = weight(value);
        if bytes > MAX_CACHED_PREVIEW_BYTES {
            return;
        }
        while self.entries.len() >= MAX_CACHED_PREVIEWS
            || self.entries.iter().map(|entry| entry.1).sum::<usize>() + bytes
                > MAX_CACHED_PREVIEW_BYTES
        {
            self.entries.pop_front();
        }
        self.entries.push_back((copy_preview(value), bytes));
    }
}

pub(super) fn preview(
    job: &JobContext,
    source: &dyn AssetSource,
    path: &str,
    entry: Option<&str>,
    slot: usize,
) -> Result<Inspection, String> {
    job.checkpoint()?;
    let data = source.read(path).string_err()?;
    job.after_read()?;
    let digest = Sha256::digest(&data.bytes).into();
    let key =
        PreviewResourceIdentity::from_digest(digest, entry, slot, DECODER_REVISION).string_err()?;
    let cached = job.cache.lock().expect("preview cache lock").get(&key);
    let mut resource = match cached {
        Some(resource) => resource,
        None => {
            job.checkpoint()?;
            let mut resource = decode_preview(&data.bytes, entry, slot).string_err()?;
            job.checkpoint()?;
            resource.identity = Some(Box::new(
                PreviewResourceIdentity::from_digest(
                    digest,
                    resource.selected_archive_entry.as_deref(),
                    slot,
                    DECODER_REVISION,
                )
                .string_err()?,
            ));
            job.cache
                .lock()
                .expect("preview cache lock")
                .insert(&resource);
            resource
        }
    };
    job.checkpoint()?;
    if let Some(entry) = entry {
        resource.summary = format!("Archive entry {entry}: {}", resource.summary);
    }
    Ok(Inspection::Preview {
        info: data.info,
        resource,
    })
}

#[cfg(test)]
mod tests;
