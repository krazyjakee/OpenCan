//! Static original sprite registration tables consumed during match preparation.

// Original4496e0 registered IDs, including distinct aliases for wflydn.
// These filenames are lookup facts; no original asset bytes are shipped.
pub(in crate::hotseat_match) const MOVEMENT_SPRITES: [(u32, &str); 16] = [
    (0x18, r"data\spr\wjump.spr"),
    (0x1b, r"data\spr\wflyup.spr"),
    (0x1c, r"data\spr\wflydn.spr"),
    (0x1d, r"data\spr\wflylnk.spr"),
    (0x1e, r"data\spr\wbackflp.spr"),
    (0x1f, r"data\spr\wland1.spr"),
    (0x22, r"data\spr\wland2.spr"),
    (0x25, r"data\spr\wwalk.spr"),
    (0x28, r"data\spr\wbrth1.spr"),
    (0x2b, r"data\spr\wbrth2.spr"),
    (0x17, r"data\spr\wroll.spr"),
    (0x1ad, r"data\spr\wslide.spr"),
    (0x1b0, r"data\spr\wsldlk1.spr"),
    (0x1b3, r"data\spr\wsldlk2.spr"),
    (0x1b6, r"data\spr\wtwang.spr"),
    (0x2e, r"data\spr\wflydn.spr"),
];

// Selected weapon draw/aim/throw/undraw and ordinary death registrations.
pub(in crate::hotseat_match) const ACTION_SPRITES: [(u32, &str); 11] = [
    (0xe, r"data\spr\wdie.spr"),
    (0xf, r"data\spr\wdieu.spr"),
    (0x12, r"data\spr\wfly1.spr"),
    (0x159, r"data\spr\wbazlnk.spr"),
    (0x15c, r"data\spr\wbaz.spr"),
    (0x15f, r"data\spr\wbazbak.spr"),
    (0x87, r"data\spr\wthrow.spr"),
    (0x8a, r"data\spr\wthrbak.spr"),
    (0xa6, r"data\spr\wgrnlnk.spr"),
    (0x8d, r"data\spr\wthrgrn.spr"),
    (0xa9, r"data\spr\wgrnbak.spr"),
];

// Original4496e0 normal world overlays: the two admitted team identities,
// all three grave damage bands and the shared rope/cursor/status providers.
pub(in crate::hotseat_match) const WORLD_PRESENTATION_SPRITES: [(u32, &str); 16] = [
    (0x1da, r"data\spr\ropecuff.spr"),
    (0x1db, r"data\spr\ropetip.spr"),
    (0x23f, r"data\spr\crossr1.spr"),
    (0x240, r"data\spr\crossb1.spr"),
    (0x245, r"data\spr\crossr2.spr"),
    (0x246, r"data\spr\crossb2.spr"),
    (0x24b, r"data\spr\crossr3.spr"),
    (0x24c, r"data\spr\crossb3.spr"),
    (0x25b, r"data\spr\blob.spr"),
    (0x262, r"data\spr\arrowdnr.spr"),
    (0x263, r"data\spr\arrowdnb.spr"),
    (0x27a, r"data\spr\tcloud.spr"),
    (0x25c, r"data\spr\crshairr.spr"),
    (0x25d, r"data\spr\crshairb.spr"),
    (0x268, r"data\spr\cursorr.spr"),
    (0x269, r"data\spr\cursorb.spr"),
];

//The remaining four original team colours are optional449120 registrations.
//Load present rows through the same checked/paletted path, preserving the
//existing mandatory16-row fixture contract and original missing-handle no-op.
pub(in crate::hotseat_match) const ADDITIONAL_WORLD_PRESENTATION_SPRITES: [(u32, &str); 33] = [
    (3, r"data\spr\clouds.spr"),
    (4, r"data\spr\cloudm.spr"),
    (5, r"data\spr\cloudl.spr"),
    (0x241, r"data\spr\crossg1.spr"),
    (0x242, r"data\spr\crossy1.spr"),
    (0x243, r"data\spr\crossp1.spr"),
    (0x244, r"data\spr\crossc1.spr"),
    (0x247, r"data\spr\crossg2.spr"),
    (0x248, r"data\spr\crossy2.spr"),
    (0x249, r"data\spr\crossp2.spr"),
    (0x24a, r"data\spr\crossc2.spr"),
    (0x24d, r"data\spr\crossg3.spr"),
    (0x24e, r"data\spr\crossy3.spr"),
    (0x24f, r"data\spr\crossp3.spr"),
    (0x250, r"data\spr\crossc3.spr"),
    (0x25e, r"data\spr\crshairg.spr"),
    (0x25f, r"data\spr\crshairy.spr"),
    (0x260, r"data\spr\crshairp.spr"),
    (0x261, r"data\spr\crshairc.spr"),
    (0x264, r"data\spr\arrowdng.spr"),
    (0x265, r"data\spr\arrowdny.spr"),
    (0x266, r"data\spr\arrowdnp.spr"),
    (0x267, r"data\spr\arrowdnc.spr"),
    (0x26a, r"data\spr\cursorg.spr"),
    (0x26b, r"data\spr\cursory.spr"),
    (0x26c, r"data\spr\cursorp.spr"),
    (0x26d, r"data\spr\cursorc.spr"),
    (0x26e, r"data\spr\markerr.spr"),
    (0x26f, r"data\spr\markerb.spr"),
    (0x270, r"data\spr\markerg.spr"),
    (0x271, r"data\spr\markery.spr"),
    (0x272, r"data\spr\markerp.spr"),
    (0x273, r"data\spr\markerc.spr"),
];

// Original4496e0 registers every 41d150 standing fidget (0x41d150). Normal
// installations supply all fifteen; profiles without the complete set never
// reach that visit, so its countdown and both 1138 draws stay untouched.
pub(in crate::hotseat_match) const FIDGET_SPRITES: [(u32, &str); 15] = [
    (0x30, r"data\spr\wblink1.spr"),
    (0x33, r"data\spr\wblink2.spr"),
    (0x36, r"data\spr\wglnce1.spr"),
    (0x39, r"data\spr\wglnce2.spr"),
    (0x3c, r"data\spr\wbghead.spr"),
    (0x42, r"data\spr\wpeek.spr"),
    (0x45, r"data\spr\wulook.spr"),
    (0x48, r"data\spr\wolook.spr"),
    (0x4b, r"data\spr\wscrtch.spr"),
    (0x51, r"data\spr\wmunch.spr"),
    (0x54, r"data\spr\wtache.spr"),
    (0x57, r"data\spr\wlazy.spr"),
    (0x5a, r"data\spr\wscarey.spr"),
    (0x3f, r"data\spr\wfist.spr"),
    (0x4e, r"data\spr\waccuse.spr"),
];

// Original4496e0 registration; selected only when IDs2/4 are offered.
pub(in crate::hotseat_match) const HOMING_SPRITES: [(u32, &str); 3] = [
    (0x162, r"data\spr\wbz2lnk.spr"),
    (0x165, r"data\spr\wbaz2.spr"),
    (0x168, r"data\spr\wbz2bak.spr"),
];

// Original4496e0 registration, selected by4238f0 descriptor94 and420060.
pub(in crate::hotseat_match) const CLUSTER_SPRITES: [(u32, &str); 9] = [
    (0xaf, r"data\spr\wclslnk.spr"),
    (0xac, r"data\spr\wthrcls.spr"),
    (0xb2, r"data\spr\wclsbak.spr"),
    (0xb8, r"data\spr\whcllnk.spr"),
    (0xb5, r"data\spr\wthrhcl.spr"),
    (0xbb, r"data\spr\whclbak.spr"),
    (0xc1, r"data\spr\wbanlnk.spr"),
    (0xbe, r"data\spr\wthrban.spr"),
    (0xc4, r"data\spr\wbanbak.spr"),
];

// Exact selected4496e0 registration rows retained by the bounded57 group.
// Flags0 on every row; preparation still checks actual archive SPR metadata.
pub(in crate::hotseat_match) const ANIMAL_SPRITES: &[(u32, &str)] = &[
    (0xeb, r"data\spr\wcowlnk.spr"),
    (0xf1, r"data\spr\wshplnk.spr"),
    (0xfd, r"data\spr\wwmnlnk.spr"),
    (0x103, r"data\spr\wwmn2lk.spr"),
    (0xf7, r"data\spr\wclnlnk.spr"),
    (456, r"data\spr\cowwalk.spr"),
    (458, r"data\spr\sally.spr"),
    (459, r"data\spr\woman.spr"),
    (460, r"data\spr\sheepwlk.spr"),
    (461, r"data\spr\clonewlk.spr"),
    (466, r"data\spr\spsheep1.spr"),
    (467, r"data\spr\spsheep2.spr"),
    //4377f0's complete animal flight particle uses this same4496e0 Gfx row.
    (0x1f9, r"data\spr\kamismk.spr"),
    (629, r"data\spr\hexhaust.spr"),
    (509, r"data\spr\sheepfal.spr"),
    //42cde0 Salvation Army +148: her tambourine children.
    (0x1e5, r"data\spr\tamborin.spr"),
];

// Cached44d990/query232 registers these in group2 from the selected
// Water.dir with an empty prefix; these are distinct SPR bytes from Gfx.dir.
pub(in crate::hotseat_match) const ANIMAL_WATER_SPRITES: &[(u32, &str)] = &[
    (0x216, "cowwalk.spr"),
    (0x217, "sally.spr"),
    (0x218, "woman.spr"),
    (0x219, "sheep.spr"),
    (0x21a, "clone.spr"),
    (0x22d, "tamborin.spr"),
];

// Selected4496e0 registrations, all flags0. The common after-fire87 pose is
// already prepared by the ordinary movement/action profile. These Gfx records
// remain distinct from the selected theme's static Water records below.
pub(in crate::hotseat_match) const DYNAMITE_GFX_SPRITES: &[(u32, &str)] = &[
    (0xd9, r"data\spr\wdynlnk.spr"),
    (0x1ee, r"data\spr\dynamite.spr"),
];
pub(in crate::hotseat_match) const MINE_GFX_SPRITES: &[(u32, &str)] = &[
    (0xe5, r"data\spr\wminlnk.spr"),
    (0x1d5, r"data\spr\mineon.spr"),
    (0x1d6, r"data\spr\mineoff.spr"),
];
pub(in crate::hotseat_match) const HOLY_GFX_SPRITES: &[(u32, &str)] = &[
    (0xd0, r"data\spr\wthrhgr.spr"),
    (0xd3, r"data\spr\whgrlnk.spr"),
    (0x1e3, r"data\spr\hgrenade.spr"),
];

// Cached44d990/query232: selected Water.dir group2, flags0. These
// ThemePacked32 records are independent of the still-required Gfx poses.
pub(in crate::hotseat_match) const PLACED_WATER_SPRITES: &[(u32, &str)] = &[
    (0x21f, "mineon.spr"),
    (0x220, "mineoff.spr"),
    (0x22b, "hgrenade.spr"),
    (0x236, "dynamite.spr"),
];

pub(in crate::hotseat_match) const MOBILITY_SPRITES: &[(u32, &str)] = &[
    (0x135, r"data\spr\wtellnk.spr"),
    (0x138, r"data\spr\wteltlk.spr"),
    (0x13e, r"data\spr\wteldsv.spr"),
    (0x13b, r"data\spr\wtelbak.spr"),
    (0x15, r"data\spr\wbungee.spr"),
    (0x76, r"data\spr\wparalnk.spr"),
    (0x77, r"data\spr\wparacht.spr"),
    (0x78, r"data\spr\wparbak.spr"),
];
pub(in crate::hotseat_match) const TERRAIN_TOOL_SPRITES: &[(u32, &str)] = &[
    (0x6a, r"data\spr\wblowlk.spr"),
    (0x70, r"data\spr\wblowa.spr"),
    (0x73, r"data\spr\wbloww.spr"),
    (0x90, r"data\spr\wdrllnk.spr"),
    (0x93, r"data\spr\wdrill.spr"),
    (0x94, r"data\spr\wdrlbak.spr"),
    (0x5e, r"data\spr\whatlnk.spr"),
    (0x61, r"data\spr\whatbak.spr"),
];
pub(in crate::hotseat_match) const ROPE_AIM_SPRITES: &[(u32, &str)] = &[
    (0x16b, r"data\spr\wbatlnk.spr"),
    (0x16e, r"data\spr\wbataim.spr"),
    (0x171, r"data\spr\wbatfrd.spr"),
    (0x16, r"data\spr\wbatrope.spr"),
];

pub(in crate::hotseat_match) const PETROL_SPRITES: &[(u32, &str)] = &[
    (0xc7, r"data\spr\wthrpbm.spr"),
    (0xca, r"data\spr\wpbmlnk.spr"),
];

pub(in crate::hotseat_match) const MELEE_SPRITES: &[(u32, &str)] = &[
    (0x1f7, r"data\spr\fireball.spr"),
    (0x1f8, r"data\spr\firehit.spr"),
    (0x1f9, r"data\spr\kamismk.spr"),
    (0x1fa, r"data\spr\basehit.spr"),
    (0x141, r"data\spr\wbndlnk.spr"),
    (0x144, r"data\spr\wfirbl1.spr"),
    (0x147, r"data\spr\wfirbl2.spr"),
    (0x7b, r"data\spr\wkamlnk.spr"),
    (0x7e, r"data\spr\wkamjmp.spr"),
    (0x7f, r"data\spr\wkami1.spr"),
    (0x80, r"data\spr\wkami2.spr"),
    (0x81, r"data\spr\wkami3.spr"),
    (0x82, r"data\spr\wkami4.spr"),
    (0x83, r"data\spr\wkami5.spr"),
    (0x14e, r"data\spr\wpnclnk.spr"),
    (0x151, r"data\spr\wpncup.spr"),
    (0x152, r"data\spr\wpnctop.spr"),
    (0x153, r"data\spr\wpncbak.spr"),
    (0x97, r"data\spr\wbsblnk.spr"),
    (0x9a, r"data\spr\wbsbaim.spr"),
    (0x9d, r"data\spr\wbsbswn.spr"),
    (0x109, r"data\spr\wprdlnk.spr"),
    (0x123, r"data\spr\wprod.spr"),
];
