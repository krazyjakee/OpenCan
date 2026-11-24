//! Bounded ordinary-Start reuse and one off-thread preparation transaction.
//! The worker owns proposed inputs only. Adoption and seed/session commits stay
//! with DesktopShell; cancellation never advances a live engine or UI state.
use super::preparation_reads::{PreparationReads, Reads};
use super::{
    CheckedHotseatSetup, MatchResourceSelection, NormalHotseatFactory, NormalHotseatRuntime,
    PreparedHotseatStart, PreparedMatchResources, SupportedMatchOptions,
};
use crate::desktop::hotseat::{HotseatLaunch, HotseatRuntime, PreparedHotseat};
use crate::shell::Shell;
use sha2::{Digest, Sha256};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU8, Ordering},
    mpsc,
};
use w2_app::{MatchDraft, ValidationAcceptance};
use w2_assets::NativeDirectory;

#[derive(Clone, Default)]
pub struct MatchPreparationCache(Arc<Mutex<Cache>>);

#[derive(Default)]
struct Cache {
    source: Option<Arc<NativeDirectory>>,
    reads: Reads,
    prepared: Option<CachedResources>,
}

#[derive(PartialEq, Eq)]
struct ResourceKey {
    setup: CheckedHotseatSetup,
    options: Vec<u8>,
    weapons: Vec<u8>,
    selection: MatchResourceSelection,
    landscape: Option<[u8; 32]>,
}

impl ResourceKey {
    fn new(
        launch: &HotseatLaunch<'_>,
        landscape: Option<&[u8]>,
        friction: u8,
    ) -> Result<Self, String> {
        Ok(Self {
            // This is the checked pre-permutation configuration, with no seed
            // or RNG draws. Every roster/option/weapon-dependent resource input
            // participates; continuation's shuffled order is initialized anew.
            setup: CheckedHotseatSetup::from_setup(
                launch.setup,
                launch.draft,
                launch.choices,
                friction,
            )?,
            options: launch
                .setup
                .imported_options()
                .ok_or("Select an option scheme.")?
                .raw_bytes()
                .to_vec(),
            weapons: launch
                .setup
                .imported_weapons()
                .ok_or("Select a weapon scheme.")?
                .raw_bytes()
                .to_vec(),
            selection: launch.resources.clone(),
            landscape: landscape.map(|bytes| Sha256::digest(bytes).into()),
        })
    }
}

struct CachedResources {
    key: ResourceKey,
    resources: PreparedMatchResources,
    sprites: super::runtime::PreparedSprites,
}

/// Owned small request. The optional preview scene is not an authoritative
/// factory input: the normal owner prepares its scene from these checked bytes.
struct OwnedLaunch {
    setup: Shell,
    draft: MatchDraft,
    source: Arc<NativeDirectory>,
    resources: MatchResourceSelection,
    choices: SupportedMatchOptions,
    order: Option<super::StartOrderRequest>,
    seed: u32,
}
impl OwnedLaunch {
    fn new(launch: HotseatLaunch<'_>) -> Result<Self, String> {
        Ok(Self {
            setup: launch.setup.clone(),
            draft: launch.draft.clone(),
            source: Arc::clone(
                launch
                    .data
                    .ok_or("Choose the original game-data folder before starting.")?,
            ),
            resources: launch.resources,
            choices: launch.choices,
            order: launch.start_order,
            seed: launch.new_seed,
        })
    }
    fn borrowed(&self) -> HotseatLaunch<'_> {
        HotseatLaunch {
            setup: &self.setup,
            draft: &self.draft,
            data: Some(&self.source),
            scene: None,
            resources: self.resources.clone(),
            choices: self.choices,
            start_order: self.order,
            new_seed: self.seed,
        }
    }
}

struct PreparedSend {
    acceptance: ValidationAcceptance,
    runtime: Box<dyn HotseatRuntime + Send>,
}

pub struct PreparationJob {
    receiver: mpsc::Receiver<Result<PreparedSend, String>>,
    cancelled: Arc<AtomicBool>,
    stage: Arc<AtomicU8>,
}
impl PreparationJob {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn message(&self) -> &'static str {
        if self.cancelled() {
            return "Cancelling match preparation…";
        }
        match self.stage.load(Ordering::Acquire) {
            0 => "Checking match resources…",
            1 => "Preparing the landscape and teams…",
            _ => "Preparing match graphics…",
        }
    }
    pub fn poll(&self) -> Option<Result<PreparedHotseat, String>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result.map(|prepared| PreparedHotseat {
                acceptance: prepared.acceptance,
                runtime: prepared.runtime,
            })),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                "Match preparation stopped unexpectedly. Previous selections are retained.".into(),
            )),
        }
    }
}
impl Drop for PreparationJob {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl MatchPreparationCache {
    pub(crate) fn spawn(
        &self,
        launch: HotseatLaunch<'_>,
        landscape: Option<Arc<[u8]>>,
    ) -> Result<PreparationJob, String> {
        let owned = OwnedLaunch::new(launch)?;
        let cache = self.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let stage = Arc::new(AtomicU8::new(0));
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancel = Arc::clone(&cancelled);
        let progress = Arc::clone(&stage);
        std::thread::Builder::new()
            .name("w2-match-prepare".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let result = cache
                    .prepare_runtime(owned.borrowed(), landscape.as_deref(), &cancel, &progress)
                    .map(|runtime| PreparedSend {
                        acceptance: runtime.core.acceptance,
                        runtime: Box::new(crate::action_replay::ActionReplayRuntime::new(runtime)),
                    });
                let _ = sender.send(result);
            })
            .map_err(|error| format!("Could not prepare the match in the background: {error}"))?;
        Ok(PreparationJob {
            receiver,
            cancelled,
            stage,
        })
    }

    fn prepare_runtime(
        &self,
        launch: HotseatLaunch<'_>,
        landscape: Option<&[u8]>,
        cancel: &AtomicBool,
        stage: &AtomicU8,
    ) -> Result<NormalHotseatRuntime, String> {
        let source = launch
            .data
            .ok_or("Choose the original game-data folder before starting.")?;
        // A preparation that panicked or whose retained reads no longer match
        // the data leaves nothing worth reusing. Start afresh rather than
        // refuse every later Start until the client restarts (#95).
        let mut cache = self.0.lock().unwrap_or_else(|poisoned| {
            let mut cache = poisoned.into_inner();
            *cache = Cache::default();
            cache
        });
        if cache
            .source
            .as_ref()
            .is_none_or(|retained| !Arc::ptr_eq(retained, source))
            || PreparationReads::validate(source, &cache.reads).is_err()
        {
            *cache = Cache {
                source: Some(Arc::clone(source)),
                ..Default::default()
            };
        }
        let key = cache
            .prepared
            .as_ref()
            .map(|prepared| ResourceKey::new(&launch, landscape, prepared.key.setup.friction_byte))
            .transpose()?;
        let reuse = cache
            .prepared
            .as_ref()
            .zip(key.as_ref())
            .is_some_and(|(old, key)| old.key == *key);
        if !reuse {
            cache.prepared = None;
            cache.reads.clear();
        }
        if cancel.load(Ordering::Acquire) {
            return Err("Match preparation cancelled.".into());
        }
        stage.store(1, Ordering::Release);
        let reads = PreparationReads::retained(source.as_ref(), std::mem::take(&mut cache.reads));
        let retained = cache
            .prepared
            .as_ref()
            .map(|prepared| prepared.resources.clone());
        let start =
            PreparedHotseatStart::prepare_for_launch_reusing(&launch, &reads, landscape, retained);
        cache.reads = reads.into_reads();
        let start = start?;
        PreparationReads::validate(source, &cache.reads)?;
        if cancel.load(Ordering::Acquire) {
            return Err("Match preparation cancelled.".into());
        }
        let key = ResourceKey::new(&launch, landscape, start.configuration.friction_byte)?;
        let resources = (!reuse).then(|| start.resources.clone());
        stage.store(2, Ordering::Release);
        let runtime = NormalHotseatFactory::finish_runtime(
            launch,
            start,
            cache.prepared.as_ref().map(|prepared| &prepared.sprites),
        )?;
        if let Some(resources) = resources {
            cache.prepared = Some(CachedResources {
                key,
                resources,
                sprites: runtime.prepared_sprites(),
            });
        }
        PreparationReads::validate(source, &cache.reads)?;
        if cancel.load(Ordering::Acquire) {
            return Err("Match preparation cancelled.".into());
        }
        Ok(runtime)
    }
}
