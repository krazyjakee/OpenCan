# Walking render audit

The normal match painter placed `wwalk.spr` at the collision X. The original
`0x41c0c0` draw rule uses the retained walk-cycle origin (`control.word_1e4`)
when mode is `0x66` and the provider resource is `0x25`. The manual walking
preview already implements this rule in `project_flat_walk`.

The artwork contains horizontal travel inside its 60 × 60 canvas. Applying
collision travel again makes the worm move too far during the cycle, then
snap backward as frame 14 returns to frame 0. On flat ground the collision
position advances nine source pixels per complete cycle. With the cycle
origin, the resetting artwork and the advancing origin cancel at the wrap.

For example, with a cycle beginning at X=0 and unobstructed rightward walking:

| Tick | Frame | Collision X | Cycle origin X | Old rectangle left | Correct rectangle left |
| --- | --- | --- | --- | --- | --- |
| 14 | 12 | 9 | 0 | 7 | -2 |
| 15 | 13 | 9 | 0 | 8 | -1 |
| 16 | 14 | 9 | 0 | 9 | 0 |
| 17 | 0 | 9 | 9 | 0 | 0 |
| 18 | 1 | 9.5 | 9 | 0 | 0 |

These rows reconstruct the recovered movement/phase rules and observed frame
metadata at committed ticks. The old frame-14 to frame-0 transition moves the
rectangle backward nine source pixels (36 screen pixels at 4× zoom).

A second problem remains if the collision interpolation offset is applied to
this cycle-origin draw: the offset ramps toward zero during a tick, then resets
on the next tick even when the artwork is unchanged. Flat walking therefore
uses the committed frame and origin together for horizontal placement. Vertical
interpolation remains active. Horizontal animation retains the simulation's
50 Hz cadence; drawing more often does not advance its phase.

## Original frame metadata

These are numeric observations of the local `data\spr\wwalk.spr` resource.
`dx` is the right-facing rectangle's left edge relative to the cycle origin:
`-width + offset_x`. The changing rectangle extent describes the worm's gait;
its edges are not interchangeable with a fixed body landmark.

| Frame | Width | Height | Offset X | Offset Y | dx |
| --- | --- | --- | --- | --- | --- |
| 0 | 20 | 27 | 11 | 14 | -9 |
| 1 | 20 | 27 | 11 | 14 | -9 |
| 2 | 24 | 26 | 15 | 13 | -9 |
| 3 | 24 | 26 | 15 | 13 | -9 |
| 4 | 24 | 27 | 15 | 14 | -9 |
| 5 | 28 | 26 | 19 | 13 | -9 |
| 6 | 28 | 26 | 19 | 13 | -9 |
| 7 | 28 | 26 | 19 | 13 | -9 |
| 8 | 28 | 27 | 21 | 14 | -7 |
| 9 | 24 | 27 | 18 | 14 | -6 |
| 10 | 24 | 28 | 20 | 15 | -4 |
| 11 | 24 | 28 | 21 | 15 | -3 |
| 12 | 24 | 29 | 22 | 16 | -2 |
| 13 | 20 | 28 | 19 | 15 | -1 |
| 14 | 20 | 27 | 20 | 14 | 0 |

## Validation used for this audit

`research/local/walk-frame-audit-20261021/walk_cycle_audit.rs` supplies an owned fifteen-frame sprite containing a moving
landmark. It inspects actual normal-runtime painted meshes across every redraw,
including frame changes and cycle wrap, at 60, 120, 144 and 240 Hz, in both
walking directions, with camera follow on/off and ideal/live clocks. The shared
frame harness also checks that drawing changes neither canonical state nor RNG.
Unlike the earlier walking test, this check does not skip frame changes.
Measurements inspect the CPU painter's emitted meshes; the visual comparison
reconstructs placement from decoded original frames, rather than claiming a
GPU capture or monitor timing measurement.

The opt-in `walking_original_asset_frame_audit` loads the local original walking
resource into the same synthetic match, using the fixture body color to avoid
exhausting its synthetic palette. Original frame geometry, phase metadata and
nonzero pixel masks remain intact; the contact sheet retains original colors.
The check compares all fifteen actual frames
against the recovered placement formula at every redraw and writes a CSV.
No original artwork is included in the audit fixture.

Validation uses a detached checkout of the starting commit plus the painter fix
and audit module. Its older intermediate-mesh assertion is updated to expect
held horizontal walking frames, while retaining the projectile interpolation,
canonical-state and replay checks. Concurrent changes in the main workspace remove its existing
test infrastructure, so that unrelated work is preserved. The audit fixture and
checkout are local evidence, rather than additions to the changing test tree.

Run the local original-asset audit from the repository root:

```sh
W2_WALK_AUDIT_GFX="$PWD/game/Data/Gfx/Gfx.dir" \
W2_WALK_AUDIT_CSV="$PWD/walking-audit.csv" \
rtk cargo test --manifest-path research/local/walk-frame-audit-20261021/source/Cargo.toml \
  -p w2-client --lib walking_original_asset_frame_audit -- --ignored --nocapture
```

The local decoded contact sheet and CSV are retained under
`research/local/walk-frame-audit-20261021/` (ignored by Git).
## Results

The unpatched painter fails the moving-landmark regression while collision
travel remains monotonic. The patched regression passes all 32 configurations.
The complete isolated transform/presentation suite passes: 11 passed, one
opt-in asset test ignored. That original-frame test was then run explicitly
and also passes: 3536 redraws, all fifteen frames in each
configuration, and a maximum placement error of 0.0 source pixels.

The final main-workspace `cargo check -p w2-client` passes. An earlier attempt
encountered an unrelated dangling doc comment during concurrent test removal;
the subsequent workspace edits resolved it without changes from this audit.
The painter also passes `rustfmt --check` and the scoped diff whitespace check.

## Slope variants

After the cycle-origin choice, `0x41c0c0` picks the drawn row (`0x41c153`).
A byte table at `0x41c418`, indexed by `id - 0xe` for IDs `0xe..=0x1b6`,
sends 131 base rows to the slope case at `0x41c16f`. These include walking
(`0x25`), breathing, fidgets, jump/land, death and every weapon link, aim and
put-away row. That case adds 1 (`…u.spr`) when the actor's `+0x1a4` latch is
negative and 2 (`…d.spr`) when it is positive. Flight, backflip, roll and
drowning rows have no variants. Blowtorch work (`0x73`) instead uses the aim
(`0x41c187`): `clamp((aim*6 + 0x8000) >> 16, 2, 4)` gives 4 → `+1` and 2 → `+2`.

The latch is simulation state, owned by `w2_sim::control_reconcile`
(`0x41e12e`). It multiplies facing (`+0x1a0`) by the ground angle (`+0x188`,
from `0x414810`, where ground rising to the right is negative). A flat latch
becomes `-1` (uphill) only below `-0x547a` (about 18°) and `+1` (downhill)
only above `+0x547a`. It returns to flat only when the product's sign reverses
or reaches zero. A right-facing worm on ground rising to the right therefore
draws `wwalku`, and a left-facing worm on that ground draws `wwalkd`.

The painter applies this choice at the single worm draw site,
`slope_pose::drawn_resource`. Resource preparation adds the registered `+1/+2`
rows of every prepared family. They are kept outside the replay-bound sprite
list because they affect only drawing. An archive that lacks a registered
variant keeps the flat row.

Cycle-origin placement still holds. The `0x25`/mode `0x66` test runs before
the row swap, so all three walking rows draw at `control.word_1e4`. Local
`wwalku.spr` and `wwalkd.spr` share `wwalk.spr`'s 60 × 60 canvas, 15 frames
and phase header (fields `1, 60, 60`). Each still spans nine pixels per
cycle, so the frame-14 to frame-0 wrap stays continuous:

| Row | Frame 0 dx | Frame 14 dx | Height range |
| --- | --- | --- | --- |
| `wwalk` (`0x25`) | -9 | 0 | 26–29 |
| `wwalku` (`0x26`) | -8 | +1 | 29–33 |
| `wwalkd` (`0x27`) | -9 | 0 | 27–30 |

When the latch changes mid-cycle, the uphill row begins one pixel further
right than the flat row. The original shares this offset.

Other parts of `0x41c0c0` are still not drawn: the blowtorch's own
cycle-origin draw (mode `0x71`, row `0x73`, at `0x41c110`) and the
position-selected `wfly1..3` rows (`0x12`, at `0x41c1b8`). Slope checks are
left to human QA.
