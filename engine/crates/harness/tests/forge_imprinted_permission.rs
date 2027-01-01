//! D-891. A local graveyard imprint creates an independent play permission.
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHEST: &str = "Name:Test Storage Chest\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Store | TriggerDescription$ Text.\n\
 SVar:Store:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Permanent.YouOwn | Imprint$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | Duration$ Permanent | RememberObjects$ Imprinted | ForgetOnMoved$ Exile | StaticAbilities$ Open | SubAbility$ End\n\
 SVar:Open:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlay$ True\n\
 SVar:End:DB$ Cleanup | ClearImprinted$ True\n\
 S:Mode$ ReduceCost | Amount$ 1 | Type$ Spell | Activator$ You | ValidCard$ Card.!wasCastFromYourHand\n\
 Oracle:You may play the stored card while it remains in exile.";
const MOUSE: &str = "Name:Test Blue Mouse\nManaCost:1 U\nTypes:Creature Mouse\nPT:1/2\nOracle:";
const RUST: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Empty\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Hide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHEST, MOUSE, RUST, VOID, HIDE], &[]),
        891,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Storage Chest", "Test Dust", "Test Empty", "Test Hide"],
    );
    sc
}

#[test]
fn the_graveyard_filter_is_checked_when_the_trigger_goes_up_and_at_resolution() {
    for respond in [false, true] {
        let mut sc = scene();
        let chosen = sc.card(A, Graveyard, "Test Blue Mouse");
        let theirs = sc.card(B, Graveyard, "Test Blue Mouse");
        let other = sc.card(A, Graveyard, "Test Dust");
        sc.cards(A, Battlefield, &["Island", "Island"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Storage Chest").pass_all();
        for id in [theirs, other] {
            assert!(
                !s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
            );
        }
        s.target_object(chosen);
        if respond {
            s.cast("Test Empty").target_object(chosen).pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Exile, "Test Blue Mouse").is_some());
        assert_eq!(s.can_cast("Test Blue Mouse"), !respond);
    }
}

#[test]
fn the_permission_survives_the_source_but_the_discount_does_not() {
    for lands in [1, 4] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &vec!["Island"; lands]);
        sc.card(A, Graveyard, "Test Blue Mouse");
        let mut s = Script::new(sc.build());
        s.cast("Test Storage Chest")
            .pass_all()
            .target("Test Blue Mouse")
            .pass_all();
        assert!(s.can_cast("Test Blue Mouse"));
        s.cast("Test Dust").target("Test Storage Chest").pass_all();
        assert_eq!(s.can_cast("Test Blue Mouse"), lands == 4);
        if lands == 4 {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.cast("Test Blue Mouse").pay().pass_all();
                assert_eq!(
                    g.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
                    1
                );
                g.cast("Test Hide").target("Test Blue Mouse").pass_all();
                assert!(g.find(A, Exile, "Test Blue Mouse").is_some());
                assert!(!g.can_cast("Test Blue Mouse"));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn the_stored_land_consumes_an_ordinary_land_play() {
    let mut sc = scene();
    let held = sc.card(A, Hand, "Island");
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Storage Chest").pass_all().target("Forest");
    s.cast("Test Dust")
        .target("Test Storage Chest")
        .pass_all()
        .pass_all();
    let stored = s.find(A, Exile, "Forest").unwrap();
    s.pick("play the stored land", |_, o| {
        *o == OptionDesc::PlayLand { card: stored }
    });
    assert!(s.find(A, Battlefield, "Forest").is_some());
    assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: held }));
}

#[test]
fn reject_unpaired_memory_other_durations_and_unmodeled_permissions() {
    for bad in [
        CHEST.replace("Imprint$ True", "Imprint$ False"),
        CHEST.replace("ClearImprinted$ True", "ClearRemembered$ True"),
        CHEST.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
        CHEST.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 2"),
        CHEST.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
        CHEST.replace("may play", "may cast"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
