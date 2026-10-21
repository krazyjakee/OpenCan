//! Registered identities from original44ea00/44e1d0, independent of event
//! selection. Filenames describe resources; they do not assign trigger rules,
//! speech transcripts, priorities, spatial coefficients or random draws.

pub(super) const SPEECH: [&str; 56] = [
    "Amazing.wav",         // 0x01
    "Boring.wav",          // 0x02
    "Brilliant.wav",       // 0x03
    "Bummer.wav",          // 0x04
    "Bungee.wav",          // 0x05
    "ByeBye.wav",          // 0x06
    "Collect.wav",         // 0x07
    "ComeOnThen.wav",      // 0x08
    "Coward.wav",          // 0x09
    "DragonPunch.wav",     // 0x0a
    "Drop.wav",            // 0x0b
    "Excellent.wav",       // 0x0c
    "Fatality.wav",        // 0x0d
    "Fire.wav",            // 0x0e
    "FireBall.wav",        // 0x0f
    "FirstBlood.wav",      // 0x10
    "Flawless.wav",        // 0x11
    "GoAway.wav",          // 0x12
    "Grenade.wav",         // 0x13
    "Hello.wav",           // 0x14
    "Hmm.wav",             // 0x15
    "Hurry.wav",           // 0x16
    "IllGetYou.wav",       // 0x17
    "Incoming.wav",        // 0x18
    "Jump1.wav",           // 0x19
    "Jump2.wav",           // 0x1a
    "JustYouWait.wav",     // 0x1b
    "Kamikaze.wav",        // 0x1c
    "Laugh.wav",           // 0x1d
    "LeaveMeAlone.wav",    // 0x1e
    "Missed.wav",          // 0x1f
    "Nooo.wav",            // 0x20
    "OhDear.wav",          // 0x21
    "OiNutter.wav",        // 0x22
    "ooff1.wav",           // 0x23
    "ooff2.wav",           // 0x24
    "ooff3.wav",           // 0x25
    "ow1.wav",             // 0x26
    "ow2.wav",             // 0x27
    "ow3.wav",             // 0x28
    "Oops.wav",            // 0x29
    "Orders.wav",          // 0x2a
    "Ouch.wav",            // 0x2b
    "Perfect.wav",         // 0x2c
    "Revenge.wav",         // 0x2d
    "RunAway.wav",         // 0x2e
    "Stupid.wav",          // 0x2f
    "TakeCover.wav",       // 0x30
    "Traitor.wav",         // 0x31
    "Uh-Oh.wav",           // 0x32
    "Victory.wav",         // 0x33
    "WatchThis.wav",       // 0x34
    "WhatThe.wav",         // 0x35
    "Wobble.wav",          // 0x36
    "YesSir.wav",          // 0x37
    "YoullRegretThat.wav", // 0x38
];

pub(super) const EFFECTS: [&str; 86] = [
    "CrowdPart1.wav",         // 0x01
    "CrowdPart2.wav",         // 0x02
    "NukePart1.wav",          // 0x03
    "NukePart2.wav",          // 0x04
    "NukeAnthem.wav",         // 0x05
    "WormDiePart1.wav",       // 0x06
    "WormDiePart2.wav",       // 0x07
    "WormDiePart3.wav",       // 0x08
    "WormDiePart4.wav",       // 0x09
    "WormDiePart5.wav",       // 0x0a
    "Twang1.wav",             // 0x0b
    "Twang2.wav",             // 0x0c
    "Twang3.wav",             // 0x0d
    "Twang4.wav",             // 0x0e
    "Twang5.wav",             // 0x0f
    "Twang6.wav",             // 0x10
    "CowMoo.wav",             // 0x11
    "SheepBaa.wav",           // 0x12
    "PigeonCoo.wav",          // 0x13
    "AirStrike.wav",          // 0x14
    "BlowTorch.wav",          // 0x15
    "WormPop.wav",            // 0x16
    "Sizzle.wav",             // 0x17
    "SnotPlop.wav",           // 0x18
    "Splash.wav",             // 0x19
    "Splish.wav",             // 0x1a
    "Petrol.wav",             // 0x1b
    "WormBurned.wav",         // 0x1c
    "SalvationArmy.wav",      // 0x1d
    "MagicBullet.wav",        // 0x1e
    "WormSpring.wav",         // 0x1f
    "VaseSmash.wav",          // 0x20
    "OldWoman.wav",           // 0x21
    "Fuse.wav",               // 0x22
    "Teleport.wav",           // 0x23
    "Communicator.wav",       // 0x24
    "Explosion1.wav",         // 0x25
    "Explosion2.wav",         // 0x26
    "Explosion3.wav",         // 0x27
    "ThrowPowerup.wav",       // 0x28
    "ThrowRelease.wav",       // 0x29
    "RocketPowerup.wav",      // 0x2a
    "RocketRelease.wav",      // 0x2b
    "SuperSheepRelease.wav",  // 0x2c
    "SuperSheepWhoosh.wav",   // 0x2d
    "UziFire.wav",            // 0x2e
    "MinigunFire.wav",        // 0x2f
    "ShotgunFire.wav",        // 0x30
    "ShotgunReload.wav",      // 0x31
    "HandgunFire.wav",        // 0x32
    "Ricochet.wav",           // 0x33
    "Drill.wav",              // 0x34
    "DrillImpact.wav",        // 0x35
    "NinjaRopeFire.wav",      // 0x36
    "NinjaRopeImpact.wav",    // 0x37
    "MineArm.wav",            // 0x38
    "MineTick.wav",           // 0x39
    "MineDud.wav",            // 0x3a
    "WeaponHoming.wav",       // 0x3b
    "PauseTick.wav",          // 0x3c
    "TimerTick.wav",          // 0x3d
    "SuddenDeath.wav",        // 0x3e
    "KamikazeRelease.wav",    // 0x3f
    "BaseballBatRelease.wav", // 0x40
    "BaseballBatImpact.wav",  // 0x41
    "DragonBallRelease.wav",  // 0x42
    "DragonBallImpact.wav",   // 0x43
    "FirePunchImpact.wav",    // 0x44
    "HolyDonkey.wav",         // 0x45
    "HolyDonkeyImpact.wav",   // 0x46
    "HolyGrenade.wav",        // 0x47
    "HolyGrenadeImpact.wav",  // 0x48
    "MineImpact.wav",         // 0x49
    "WormImpact.wav",         // 0x4a
    "CrossImpact.wav",        // 0x4b
    "CrateImpact.wav",        // 0x4c
    "BananaImpact.wav",       // 0x4d
    "GirderImpact.wav",       // 0x4e
    "GrenadeImpact.wav",      // 0x4f
    "KeyClick.wav",           // 0x50
    "KeyErase.wav",           // 0x51
    "WormSelect.wav",         // 0x52
    "CursorSelect.wav",       // 0x53
    "WarningBeep.wav",        // 0x54
    "TeamDrop.wav",           // 0x55
    "TeamBounce.wav",         // 0x56
];

pub(super) fn filename(cue: u32, banked: bool) -> Option<&'static str> {
    let index = usize::try_from(cue.checked_sub(1)?).ok()?;
    if banked {
        SPEECH.get(index).copied()
    } else {
        EFFECTS.get(index).copied()
    }
}
