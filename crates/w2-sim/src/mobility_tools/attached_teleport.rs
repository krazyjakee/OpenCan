use crate::ninja_rope::AttachedFireWords;

///Actual body cells written by4232d0, in source order rather than the
///different class3 attached-fire store order. Values retain all32bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum AttachedTeleportCell {
    AimLock23c = 0x23c,
    Charge21c = 0x21c,
    Uses258 = 0x258,
    Ordinal264 = 0x264,
    Total268 = 0x268,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachedTeleportOutcome {
    NotHandled,
    Ignored,
    Dispatched { reset_419480: bool },
}

pub type AttachedToolCell = AttachedTeleportCell;
pub type AttachedToolOutcome = AttachedTeleportOutcome;

///The existing normal actor supplies synchronous common stores and its ONE
///packet/factory owner. No target, body, random stream or deferred queue lives
///here. The60 caller has already performed its single45bee0 stop.
pub trait AttachedToolHost {
    type Error;
    type Packet;

    fn words(&self) -> Result<AttachedFireWords, Self::Error>;
    fn store(&mut self, cell: AttachedTeleportCell, word: u32) -> Result<(), Self::Error>;
    fn cue(&mut self, cue: u32, kind: u32) -> Result<(), Self::Error>;
    fn mode(&mut self) -> Result<u32, Self::Error>;
    fn packet_424090(&mut self) -> Result<Self::Packet, Self::Error>;
    fn dispatch_423b70(&mut self, packet: Self::Packet) -> Result<(), Self::Error>;
    fn reset_419480(&mut self) -> Result<(), Self::Error>;
}

pub use AttachedToolHost as AttachedTeleportHost;

///The attached422ef0 caller admits only these direct class4 producers. The
///saved423480 selector bytes route Drill7 and Nuclear15 to the no-cue tail,
///Teleport10 to explicit24 and Girder16 to explicit4e. The factory remains
///the actual owning family's synchronous423b70 callback.
pub fn use_attached_tool<H: AttachedToolHost>(
    host: &mut H,
) -> Result<AttachedToolOutcome, H::Error> {
    let words = host.words()?;
    if words.selected_168 == 0 || words.input_260 == 0 {
        return Ok(AttachedToolOutcome::Ignored);
    }
    let cue = match words.discriminators {
        [4, 7 | 15, _] => None,
        [4, 10, _] => Some(0x24),
        [4, 16, _] => Some(0x4e),
        _ => return Ok(AttachedToolOutcome::NotHandled),
    };
    dispatch_attached_tool(host, words, cue)
}

///Direct4232d0 for ONLY selected4/10. The captured tables select4233e5:
///explicit cue24/kind3, no bank-selector draw, no67/69 entry or forced detach.
///Snapshot mode AFTER cue, build424090, dispatch423b70, reread mode and run
///419480 only if it is unchanged. Other class4 tools retain their own owners.
pub fn use_attached_teleport<H: AttachedTeleportHost>(
    host: &mut H,
) -> Result<AttachedTeleportOutcome, H::Error> {
    let words = host.words()?;
    if words.selected_168 == 0 || words.input_260 == 0 {
        return Ok(AttachedTeleportOutcome::Ignored);
    }
    if !matches!(words.discriminators, [4, 10, _]) {
        return Ok(AttachedTeleportOutcome::NotHandled);
    }
    dispatch_attached_tool(host, words, Some(0x24))
}

fn dispatch_attached_tool<H: AttachedToolHost>(
    host: &mut H,
    words: AttachedFireWords,
    cue: Option<u32>,
) -> Result<AttachedToolOutcome, H::Error> {
    host.store(AttachedTeleportCell::AimLock23c, 0)?;
    host.store(AttachedTeleportCell::Charge21c, 0)?;
    host.store(
        AttachedTeleportCell::Uses258,
        words.uses_258.wrapping_add(1),
    )?;
    host.store(AttachedTeleportCell::Ordinal264, 1)?;
    host.store(AttachedTeleportCell::Total268, 1)?;
    if let Some(cue) = cue {
        host.cue(cue, 3)?;
    }
    let previous = host.mode()?;
    let packet = host.packet_424090()?;
    host.dispatch_423b70(packet)?;
    let reset = host.mode()? == previous;
    if reset {
        host.reset_419480()?;
    }
    Ok(AttachedTeleportOutcome::Dispatched {
        reset_419480: reset,
    })
}
