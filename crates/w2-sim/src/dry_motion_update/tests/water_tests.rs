use super::*;

fn notify(
    event: WaterMotionEvent,
    words: &mut DryMotionWords,
    services: &mut Services,
) -> Result<(), &'static str> {
    services.record(Observation::Water(event, *words));
    Ok(())
}

fn route() -> WetMotionRoute<Services> {
    WetMotionRoute {
        profile: WaterMotionProfile::ORDINARY,
        notify,
    }
}

#[test]
fn wet_registry_notification_observes_dragged_velocity_before_any_sweep_and_retains_wet_tail() {
    let mut words = actor();
    words.contact.landing.position = GroundPosition { x: 0, y: 697 << 16 };
    set_velocity(&mut words, MotionVelocity { x: 0, y: 3 << 16 });
    words.word_7c = 0x400000;
    let registry = DryMotionRegistryWords {
        waterline_334: 696,
        word_338: 0x3d70,
        ..registry()
    };
    let before = words;
    let mut services = Services::new();
    let outcome = motion_update_routed(
        &mut words,
        registry,
        &mut services,
        Some(route()),
        None,
        |_, _, _, _| panic!("empty contact source returned a contact"),
    )
    .unwrap();
    assert!(matches!(outcome, DryMotionOutcome::Updated(_)));
    assert!(matches!(services.at(0), Observation::Prepare(_)));
    let Observation::Water(WaterMotionEvent::Changed, changed) = services.at(1) else {
        panic!("wet notification must precede first sweep");
    };
    assert_eq!(
        changed.contact.landing.position,
        before.contact.landing.position
    );
    assert_eq!(changed.word_f8, 1);
    assert_eq!(
        velocity(&changed),
        MotionVelocity::new(0, fixed_mul(3 << 16, 0xcccc) + 0x3d70)
    );
    assert!(matches!(services.at(2), Observation::Query(_, _)));
    assert_eq!(words.word_f8, 1);
    assert!(words.contact.landing.position.y > before.contact.landing.position.y);
    assert_eq!(words.contact.landing.wake_f4, 0);
}

#[test]
fn leaving_water_notifies_after_actual_dry_force_queries_and_before_sweeps() {
    let mut words = actor();
    // Cross a pixel boundary during the subpixel gravity sweep. The sweep
    // correctly makes no contact query when an entire move stays in one pixel.
    words.contact.landing.position = GroundPosition::new(0, (696 << 16) + 0xffff);
    set_velocity(&mut words, MotionVelocity { x: 0, y: 0 });
    words.word_7c = 0x400000;
    words.word_f8 = 1;
    let registry = DryMotionRegistryWords {
        waterline_334: 696,
        word_338: 0x3d70,
        ..registry()
    };
    let mut services = Services::new();
    motion_update_routed(
        &mut words,
        registry,
        &mut services,
        Some(route()),
        None,
        |_, _, _, _| panic!("empty contact source returned a contact"),
    )
    .unwrap();
    let index = (0..services.count)
        .find(|index| matches!(services.at(*index), Observation::Water(_, _)))
        .unwrap();
    assert!(index > 1);
    assert!(matches!(services.at(index - 1), Observation::Query(_, _)));
    let Observation::Water(WaterMotionEvent::Changed, changed) = services.at(index) else {
        panic!()
    };
    assert_eq!(changed.word_f8, 0);
    assert_eq!(velocity(&changed).y, 0x3d70);
    assert!(matches!(services.at(index + 1), Observation::Query(_, _)));
}

#[test]
fn held_wet_body_is_filtered_before_surface_queries_or_notifications() {
    let mut words = actor();
    words.word_90 = 1;
    words.word_f8 = 1;
    words.word_7c = 0x400000;
    words.contact.landing.position.y = 700 << 16;
    let before = words;
    let mut services = Services::new();
    assert_eq!(
        motion_update_routed(
            &mut words,
            registry(),
            &mut services,
            Some(route()),
            None,
            |_, _, _, _| panic!()
        ),
        Ok(DryMotionOutcome::Skipped(DryMotionSkip::Held))
    );
    assert_eq!(words, before);
    assert_eq!(services.count, 0);
}
