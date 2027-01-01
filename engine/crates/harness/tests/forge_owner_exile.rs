//! D-2228. See docs/rules-notes/d2228-owner-exile.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::Until,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OPEN:&str="Name:Test Open Shelves
ManaCost:0
Types:Instant
A:SP$ Dig | Defined$ Player | DigNum$ 1 | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Permit
SVar:Permit:DB$ Effect | Duration$ UntilYourNextEndStep | RememberObjects$ Remembered | StaticAbilities$ Access | ForgetOnMoved$ Exile | SubAbility$ Done
SVar:Access:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlayPlayer$ CardOwner | MayPlay$ True
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Each owner has access until your next end step.";
const TOLL:&str="Name:Test Archive Toll
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand | Destination$ Exile | Origin$ Battlefield | RememberChanged$ True | SubAbility$ Permit
SVar:Permit:DB$ Effect | RememberObjects$ Remembered | ForgetOnMoved$ Exile | Duration$ Permanent | StaticAbilities$ Access,Surcharge | SubAbility$ Done
SVar:Access:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayPlayer$ CardOwner
SVar:Surcharge:Mode$ RaiseCost | Type$ Spell | ValidCard$ Card.IsRemembered+CastSa Spell.MayPlaySource | Activator$ Opponent | AffectedZone$ Exile | Amount$ 2
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const QUICK: &str = "Name:Test Quick Book
ManaCost:0
Types:Instant
A:SP$ GainLife | LifeAmount$ 2
Oracle:Text.";
const BOX: &str = "Name:Test Atlas
ManaCost:1
Types:Artifact
K:Flash
Oracle:Text.";
const OTHER: &str = "Name:Test Parcel
ManaCost:6
Types:Creature Elf
PT:1/1
K:Flash
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0
Oracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OPEN, TOLL, QUICK, BOX, OTHER], &[]),
        2228,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn zone(s: &Script, id: ObjectId, alt: bool) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ZoneCast{card,alt:a,..} if *card==id && a.is_some()==alt))
}

#[test]
fn cr_701_18_each_owner_plays_only_their_card_and_the_controller_sets_the_deadline() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Open Shelves");
    sc.card(A, Library, "Test Quick Book");
    sc.card(B, Library, "Test Quick Book");
    sc.card(C, Library, "Island");
    let old = sc.card(B, Exile, "Test Quick Book");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Shelves").pay().pass_all();
    let own = s.find(A, Exile, "Test Quick Book").unwrap();
    let other = *s
        .st
        .zones
        .exile
        .iter()
        .find(|&&id| id != old && s.st.object(id).owner == B)
        .unwrap();
    let land = s.find(C, Exile, "Island").unwrap();
    assert!(s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==own)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==other||*card==old)));
    assert!(s.events.iter().any(|e|matches!(e,Event::MayPlay{player:B,cards,until:Until::NextEndStepOf(A),..} if cards==&[other])));
    s.pass();
    assert!(s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==other)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==old||*card==own)));
    s.pass();
    assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land)));
    for _ in 0..90 {
        if s.st.turn.step == Step::End {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.step, Step::End);
    assert!(!s.can_cast("Test Quick Book"));
    s.pass();
    assert!(!s.can_cast("Test Quick Book"));
}
#[test]
fn cr_305_2_an_exiled_land_consumes_the_normal_land_play() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Open Shelves");
    sc.card(A, Library, "Island");
    let other = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Shelves").pay().pass_all();
    let id = s.find(A, Exile, "Island").unwrap();
    s.pick(
        "owner's land",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id),
    );
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLand{card} if *card==other)));
}
fn toll(owner: PlayerId, card: &str, lands: usize) -> Script {
    let mut sc = setup();
    sc.card(A, Hand, "Test Archive Toll");
    sc.card(owner, Battlefield, card);
    for _ in 0..lands {
        sc.card(owner, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Toll").target(card).pay().pass_all();
    if owner == B {
        s.pass();
    }
    assert_eq!(s.who(), owner);
    s
}
#[test]
fn cr_601_2f_only_the_opponent_pays_the_extra_mana() {
    let s = toll(A, "Test Atlas", 1);
    assert!(s.can_cast("Test Atlas"));
    let mut low = toll(B, "Test Atlas", 2);
    let id = low.find(B, Exile, "Test Atlas").unwrap();
    assert!(!zone(&low, id, false) && !low.can_cast("Test Atlas"));
    low.pass();
    assert!(!zone(&low, id, false));
    let mut enough = toll(B, "Test Atlas", 3);
    let id = enough.find(B, Exile, "Test Atlas").unwrap();
    assert!(!enough.can_cast("Test Atlas") && zone(&enough, id, false));
    enough.pick(
        "additional price",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,alt:None,..} if *card==id),
    );
    assert_ne!(enough.kind(), ChoiceKind::Priority);
    let mut loaded = Script::new(load_json(&save_json(&enough.st)).unwrap());
    for g in [&mut enough, &mut loaded] {
        g.pay().pass_all();
        assert!(g.find(B, Battlefield, "Test Atlas").is_some());
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&c| g.st.object(c).tapped)
                .count(),
            3
        );
    }
    assert_eq!(enough.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_118_9d_an_alternative_cost_keeps_the_increase() {
    for lands in 1..=2 {
        let mut s = toll(B, "Test Parcel", lands);
        let id = s.find(B, Exile, "Test Parcel").unwrap();
        assert!(!zone(&s, id, false) && !s.can_cast_with("Test Parcel"));
        assert_eq!(zone(&s, id, true), lands == 2);
        if lands == 2 {
            s.pick(
                "alternative price",
                |_, o| matches!(o,OptionDesc::ZoneCast{card,alt:Some(_),..} if *card==id),
            )
            .pay()
            .pass_all();
            assert!(s.find(B, Battlefield, "Test Parcel").is_some());
        }
    }
}
#[test]
fn unsupported_owners_and_costs_are_blocked() {
    for card in [
        OPEN.replace("CardOwner", "Opponent"),
        OPEN.replace("CardOwner", "CardOwner | MayPlayIgnoreType$ True"),
        TOLL.replace("Opponent", "Player"),
        TOLL.replace("Spell.MayPlaySource", "Spell"),
        TOLL.replace("Amount$ 2", "Amount$ X"),
        TOLL.replace("IsRemembered+", ""),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn cr_601_3_an_independent_permission_has_its_own_price() {
    let book=BOX.replace("Oracle:Text.","S:Mode$ Continuous | Affected$ Card.Self | AffectedZone$ Exile | EffectZone$ Exile | MayPlay$ True\nOracle:Text.");
    for use_toll in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[TOLL, &book], &[]),
            2229,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.card(A, Hand, "Test Archive Toll");
        let permanent = sc.card(B, Battlefield, "Test Atlas");
        sc.st.objects.get_mut(&permanent).unwrap().controller = A;
        sc.cards(B, Battlefield, &["Forest"; 4]);
        let mut s = Script::new(sc.build());
        s.cast("Test Archive Toll")
            .target_object(permanent)
            .pay()
            .pass_all();
        let card = s.find(B, Exile, "Test Atlas").unwrap();
        assert!(!zone(&s, card, false) && !s.can_cast("Test Atlas"));
        s.pass();
        assert!(zone(&s, card, false) && s.can_cast("Test Atlas"));
        if use_toll {
            s.pick("permission carrying the increase", |_, o| {
                matches!(o, OptionDesc::ZoneCast { .. })
            });
        } else {
            s.cast("Test Atlas");
        }
        s.pay().pass_all();
        assert!(s.find(B, Battlefield, "Test Atlas").is_some());
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&c| s.st.object(c).tapped)
                .count(),
            if use_toll { 3 } else { 1 }
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::ZoneCastChosen { player: B, .. })),
            usize::from(use_toll)
        );
    }
}

#[test]
fn cr_611_2a_triggered_at_end_step_leaves_access_through_the_intervening_turn() {
    let rule=OPEN.replace("Types:Instant\nA:SP$ Dig",
        "Types:Artifact\nT:Mode$ Phase | ValidPlayer$ You | Phase$ End of Turn | Execute$ Deal | TriggerZones$ Battlefield\nSVar:Deal:DB$ Dig");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&rule, QUICK], &[]),
        2228,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Open Shelves");
    sc.card(A, Library, "Test Quick Book");
    sc.card(B, Library, "Island");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.can_cast("Test Quick Book"));
    let land = s.find(B, Exile, "Island").unwrap();
    for _ in 0..80 {
        if s.st.turn.active == B && s.st.turn.step == Step::PrecombatMain && s.who() == B {
            break;
        }
        s.pass();
    }
    assert!(!s.can_cast("Test Quick Book"));
    s.pick(
        "land still available",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
    );
    for _ in 0..100 {
        if s.st.turn.active == A && s.st.turn.step == Step::End {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, A);
    assert_eq!(s.st.turn.step, Step::End);
    assert!(!s.can_cast("Test Quick Book"));
}

#[test]
fn cr_601_2f_reduction_applies_after_the_permission_increase() {
    let reducer = "Name:Test Archivist\nManaCost:2\nTypes:Enchantment\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Artifact | Activator$ You | Amount$ 2\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOLL, BOX, reducer], &[]),
        2228,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Archive Toll");
    sc.card(B, Battlefield, "Test Atlas");
    sc.card(B, Battlefield, "Test Archivist");
    let land = sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Archive Toll")
        .target("Test Atlas")
        .pay()
        .pass_all()
        .pass();
    s.pick("one generic after discount", |_, o| {
        matches!(o, OptionDesc::ZoneCast { .. })
    })
    .pay()
    .pass_all();
    assert!(s.find(B, Battlefield, "Test Atlas").is_some());
    assert!(s.st.object(land).tapped);
}
