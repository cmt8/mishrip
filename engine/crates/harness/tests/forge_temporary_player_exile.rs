//! D-2150. See docs/rules-notes/d2150-temporary-player-exile.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, Primitive, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Book of Water";
const SAGA: &str = "Name:Test Book of Water\nManaCost:0\nTypes:Enchantment Saga\n\
 K:Chapter:3:Hold,Hold,Prize\n\
 SVar:Hold:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand+nonSaga | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | Duration$ UntilHostLeavesPlay | SpellDescription$ Text.\n\
 SVar:Seats:PlayerCountPlayers$Amount\nSVar:Prize:DB$ Token | TokenScript$ test_seal | SpellDescription$ Text.\nOracle:Text.";
const SEAL: (&str, &str) = (
    "test_seal",
    "Name:Test Water Seal\nManaCost:no cost\nTypes:Creature Seal\nColors:blue\nPT:2/3\nOracle:",
);
const GEM: &str = "Name:Test Cup\nManaCost:0\nTypes:Artifact\nOracle:";
const TAKE: &str = "Name:Test Borrow Cup\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";
const BREAK: &str = "Name:Test Burn Book\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment\nOracle:Text.";
const LORE: &str = "Name:Test Reread\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | CounterType$ LORE | CounterNum$ 1 | ValidTgts$ Permanent\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SAGA, GEM, TAKE, BREAK, LORE], &[SEAL]),
        2150,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Island");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Reread",
            "Test Reread",
            "Test Burn Book",
            "Test Borrow Cup",
        ],
    );
    let id = sc.card(A, Hand, NAME);
    let words = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        words.contains("For each player, exile up to one target")
            && words.contains("non-Saga")
            && words.contains("nonland")
            && words.contains("that player controls until"),
        "{words}"
    );
    sc
}
#[test]
fn cr_608_2b_target_slots_include_yours_and_recheck_the_named_controller() {
    let mut sc = setup();
    let own = sc.card(A, Battlefield, "Test Cup");
    let stolen = sc.card(B, Battlefield, "Test Cup");
    let token = sc.card(C, Battlefield, SEAL.0);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 1);
    s.target_object(own);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        assert_eq!(g.options().len(), 1);
        g.target_object(stolen).target_object(token);
        g.cast("Test Borrow Cup")
            .target_object(stolen)
            .pass_all()
            .pass_all();
        assert_eq!(chars(&g.st, stolen).controller, A);
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(A, Exile, "Test Cup").is_some());
        assert!(!g.st.objects.contains_key(&token));
        g.cast("Test Burn Book").target(NAME).pass_all();
        assert!(g.st.zones.exile.is_empty());
        assert!(g.find(A, Battlefield, "Test Cup").is_some());
        assert!(g.find(C, Battlefield, "Test Water Seal").is_none());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn cr_610_3a_an_early_departure_takes_nothing_and_zero_targets_are_permitted() {
    for skip in [false, true] {
        let mut sc = setup();
        let cup = sc.card(A, Battlefield, "Test Cup");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(cup);
        }
        assert_eq!(s.st.stack.len(), 1);
        if !skip {
            s.cast("Test Burn Book").target(NAME).pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, "Test Cup"), Some(cup));
    }
}
#[test]
fn cr_715_both_chapters_share_the_source_and_the_sacrifice_returns_new_objects() {
    let mut sc = setup();
    let one = sc.card(A, Battlefield, "Test Cup");
    let two = sc.card(A, Battlefield, "Test Cup");
    sc.counters(one, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.options().len(), 2);
    s.target_object(one).pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    s.cast("Test Reread")
        .target(NAME)
        .pass_all()
        .target_object(two)
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast("Test Reread").target(NAME).pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.find(A, Battlefield, NAME).is_some());
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(A, Battlefield, "Test Water Seal").is_some());
    let cards =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.name(*id) == "Test Cup")
            .collect::<Vec<_>>();
    assert_eq!(cards.len(), 2);
    for id in cards {
        assert!(![one, two].contains(&id));
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    }
}
#[test]
fn reject_other_origins_bounds_and_durations() {
    for bad in [
        SAGA.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        SAGA.replace("Origin$ Battlefield", "Origin$ Hand"),
        SAGA.replace("TargetMin$ 0", "TargetMin$ Seats"),
        SAGA.replace("UntilHostLeavesPlay", "UntilEndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
