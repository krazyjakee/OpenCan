use super::{super::*, Log};
use crate::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Observe(u32, u32),
    First,
    Next,
    Query(u32),
    Health,
    SetHealth(i32),
    Draw,
    Stock(i32),
    Add(i32, u32),
    Flags,
    SetFlags(u32),
    Notice(CratePickupNotice),
    Cue,
    Booby(u32),
    Collected,
    Remove(u32),
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Host {
    objects: Log<CratePickupCandidate<u32>>,
    contents: [Option<CrateContents>; 8],
    cursor: usize,
    position: GroundPosition,
    health: i32,
    stock: i32,
    flags: u32,
    draw: u32,
    fail_remove: bool,
    calls: Log<Call>,
}
impl Host {
    fn new() -> Self {
        Self {
            objects: Log::default(),
            contents: [None; 8],
            cursor: 0,
            position: GroundPosition { x: 0, y: 0 },
            health: 100,
            stock: 127,
            flags: 0x84,
            draw: 0,
            fail_remove: false,
            calls: Log::default(),
        }
    }
    fn add(&mut self, selector: i32, quantity: u32, x: i32) {
        let identity = self.objects.len() as u32;
        self.objects.push(CratePickupCandidate {
            identity,
            category: 14,
            is_collector: false,
            position: GroundPosition { x, y: 0 },
        });
        self.contents[identity as usize] = Some(CrateContents { selector, quantity });
    }
}
impl CratePickupHost for Host {
    type Error = &'static str;
    type Identity = u32;
    fn collector_position(&self) -> GroundPosition {
        self.position
    }
    fn observe_collector(&mut self, t: u32, w: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Observe(t, w));
        Ok(())
    }
    fn first_object(&mut self) -> Result<Option<CratePickupCandidate<u32>>, Self::Error> {
        self.calls.push(Call::First);
        self.cursor = 0;
        Ok(self.objects.first().copied())
    }
    fn next_object(&mut self) -> Result<Option<CratePickupCandidate<u32>>, Self::Error> {
        self.calls.push(Call::Next);
        self.cursor += 1;
        Ok(self.objects.get(self.cursor).copied())
    }
    fn query_contents(&mut self, k: u32) -> Result<Option<CrateContents>, Self::Error> {
        self.calls.push(Call::Query(k));
        Ok(self.contents[k as usize])
    }
    fn health(&mut self, _: u32, _: u32) -> Result<i32, Self::Error> {
        self.calls.push(Call::Health);
        Ok(self.health)
    }
    fn set_health(&mut self, _: u32, _: u32, h: i32) -> Result<(), Self::Error> {
        self.calls.push(Call::SetHealth(h));
        self.health = h;
        Ok(())
    }
    fn draw_1138(&mut self) -> Result<u32, Self::Error> {
        self.calls.push(Call::Draw);
        Ok(self.draw)
    }
    fn stock(&mut self, _: u32, p: i32) -> Result<i32, Self::Error> {
        self.calls.push(Call::Stock(p));
        Ok(self.stock)
    }
    fn add_stock(&mut self, _: u32, p: i32, q: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Add(p, q));
        if self.stock >= 0 {
            self.stock = self.stock.wrapping_add(q as i32);
        }
        Ok(())
    }
    fn team_flags(&mut self, _: u32) -> Result<u32, Self::Error> {
        self.calls.push(Call::Flags);
        Ok(self.flags)
    }
    fn set_team_flags(&mut self, _: u32, f: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::SetFlags(f));
        self.flags = f;
        Ok(())
    }
    fn notify(&mut self, _: u32, n: CratePickupNotice) -> Result<(), Self::Error> {
        self.calls.push(Call::Notice(n));
        Ok(())
    }
    fn pickup_cue(&mut self, _: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Cue);
        Ok(())
    }
    fn booby_event_432(&mut self, k: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Booby(k));
        Ok(())
    }
    fn queue_collected_3ef(&mut self) -> Result<(), Self::Error> {
        self.calls.push(Call::Collected);
        Ok(())
    }
    fn remove(&mut self, k: u32) -> Result<(), Self::Error> {
        self.calls.push(Call::Remove(k));
        if self.fail_remove {
            Err("remove")
        } else {
            Ok(())
        }
    }
}

#[test]
fn query_walk_keeps_strict_range_and_cap_skip_then_stops_after_one_actual_collection() {
    let mut host = Host::new();
    host.health = 9999;
    host.add(1, 1, 65536);
    host.add(0, 1, 65535);
    host.add(19, 5, 0);
    host.add(20, 7, 0);
    let mut bag = CrateBoobyBag::new(0);
    assert_eq!(
        collect_crate(&mut host, &mut bag, 2, 3, 65536, 25),
        Ok(CratePickupOutcome::Collected(2))
    );
    assert_eq!(host.stock, 132);
    assert_eq!(
        host.calls,
        [
            Call::Observe(2, 3),
            Call::First,
            Call::Next,
            Call::Query(1),
            Call::Health,
            Call::Next,
            Call::Query(2),
            Call::Draw,
            Call::Stock(19),
            Call::Add(19, 5),
            Call::Notice(CratePickupNotice::Weapon {
                physical: 19,
                quantity: 5
            }),
            Call::Cue,
            Call::Collected,
            Call::Remove(2)
        ]
    );
}

#[test]
fn health_never_draws_booby_rng_and_caps_only_upper_bound_before_notification() {
    for (before, amount, expected) in [(9980, 25, 9999), (100, 0, 100), (i32::MAX, 1, i32::MIN)] {
        let mut host = Host::new();
        host.health = before;
        host.add(0, u32::MAX, 0);
        let mut bag = CrateBoobyBag::new(100);
        let unchanged = bag;
        assert_eq!(
            collect_crate(&mut host, &mut bag, 1, 8, 1, amount),
            Ok(CratePickupOutcome::Collected(0))
        );
        assert_eq!(host.health, expected);
        assert_eq!(bag, unchanged);
        assert_eq!(
            host.calls,
            [
                Call::Observe(1, 8),
                Call::First,
                Call::Query(0),
                Call::Health,
                Call::Health,
                Call::SetHealth(expected),
                Call::Notice(CratePickupNotice::Health(amount)),
                Call::Cue,
                Call::Collected,
                Call::Remove(0)
            ]
        );
    }
}

#[test]
fn negative_unlimited_stock_still_consumes_ticket_and_collects_without_add_or_narrowing() {
    for stock in [-1, -128, i32::MIN] {
        let mut host = Host::new();
        host.stock = stock;
        host.add(43, u32::MAX, 0);
        let mut bag = CrateBoobyBag::new(0);
        let before = bag;
        assert_eq!(
            collect_crate(&mut host, &mut bag, 1, 1, 1, 25),
            Ok(CratePickupOutcome::Collected(0))
        );
        assert_eq!(host.stock, stock);
        assert_ne!(bag, before);
        assert_eq!(
            host.calls,
            [
                Call::Observe(1, 1),
                Call::First,
                Call::Query(0),
                Call::Draw,
                Call::Stock(43),
                Call::Notice(CratePickupNotice::Weapon {
                    physical: 43,
                    quantity: u32::MAX
                }),
                Call::Cue,
                Call::Collected,
                Call::Remove(0)
            ]
        );
    }
}

#[test]
fn sentinel_unlock_is_distinct_from_inventory_and_booby_stops_before_any_grant_or_removal() {
    let mut host = Host::new();
    host.add(-1, 5, 0);
    host.add(35, 1, 0);
    let mut bag = CrateBoobyBag::new(0);
    assert_eq!(
        collect_crate(&mut host, &mut bag, 1, 1, 1, 25),
        Ok(CratePickupOutcome::Collected(0))
    );
    assert_eq!(host.flags, 0x85);
    assert_eq!(host.stock, 127);
    assert_eq!(
        host.calls,
        [
            Call::Observe(1, 1),
            Call::First,
            Call::Query(0),
            Call::Draw,
            Call::Flags,
            Call::SetFlags(0x85),
            Call::Notice(CratePickupNotice::Sentinel),
            Call::Cue,
            Call::Collected,
            Call::Remove(0)
        ]
    );
    let mut host = Host::new();
    host.add(35, 1, 0);
    host.add(43, 5, 0);
    let mut bag = CrateBoobyBag::new(100);
    host.draw = 0xffff_0005;
    assert_eq!(
        collect_crate(&mut host, &mut bag, 2, 1, 1, 25),
        Ok(CratePickupOutcome::BoobyTrapped(0))
    );
    assert_eq!(host.stock, 127);
    assert_eq!(host.health, 100);
    assert_eq!(host.flags, 0x84);
    assert_eq!(
        host.calls,
        [
            Call::Observe(2, 1),
            Call::First,
            Call::Query(0),
            Call::Draw,
            Call::Booby(0)
        ]
    );
}

#[test]
fn booby_bag_preserves_nonstandard_option_guards_full_deal_order_and_empty_diagnostic() {
    let mut bag = CrateBoobyBag::new(50);
    let outcomes = (0..10)
        .map(|_| bag.deal(0xffff_0000).unwrap())
        .collect::<Log<_>>();
    assert_eq!(outcomes, [0, 1, 1, 1, 1, 1, 0, 0, 0, 0]);
    assert_eq!(
        bag.canonical_words()[..11],
        [0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0]
    );
    assert_eq!(bag.canonical_words()[16], 10);
    assert_eq!(bag.canonical_words()[33], 0);
    //150 produces15 ones, while151 produces16 and fails the strict<16
    //guard. The unsupported empty profile still consumes its source draw.
    assert_eq!(CrateBoobyBag::new(150).canonical_words()[16], 15);
    let mut host = Host::new();
    host.add(1, 1, 0);
    let mut bag = CrateBoobyBag::new(151);
    assert_eq!(
        collect_crate(&mut host, &mut bag, 1, 1, 1, 25),
        Err(CratePickupError::UndefinedEmptyBoobyBag)
    );
    assert_eq!(
        host.calls,
        [Call::Observe(1, 1), Call::First, Call::Query(0), Call::Draw]
    );
    assert_eq!((host.stock, host.health, host.flags), (127, 100, 0x84));
}

#[test]
fn geometry_preserves_wrapped_signed_abs_and_x86_category_shift_without_early_query() {
    let mut host = Host::new();
    host.add(1, 2, i32::MIN);
    host.objects[0].category = 46; //14 modulo32.
    let mut bag = CrateBoobyBag::new(0);
    assert_eq!(
        collect_crate(&mut host, &mut bag, 1, 1, 1, 25),
        Ok(CratePickupOutcome::Collected(0))
    );
    assert_eq!(host.stock, 129);
    let mut host = Host::new();
    host.add(1, 2, 0);
    host.objects[0].is_collector = true;
    let mut bag = CrateBoobyBag::new(0);
    let before = bag;
    assert_eq!(
        collect_crate(&mut host, &mut bag, 1, 1, 1, 25),
        Ok(CratePickupOutcome::None)
    );
    assert_eq!(host.calls, [Call::Observe(1, 1), Call::First, Call::Next]);
    assert_eq!(bag, before);
}
