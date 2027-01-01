//! D-518. See docs/rules-notes/d518-zone-spell-allowances.md.
use engine_core::decision::PriceRoute;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test Moon Door\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.Zombie+YouOwn | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\nOracle:Text.";
const SPY: &str = "Name:Test Small Scope\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayLimit$ 1 | Affected$ Card.Creature+nonLand+powerLE2+TopLibrary+YouCtrl | AffectedZone$ Library | Description$ Text.\nOracle:You may look at the top card of your library any time.";
const POST: &str = "Name:Test Last Ship\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Card.nonLand+cmcLEX | AffectedZone$ Hand,Graveyard,Library,Exile,Command | Description$ Text.\n\
SVar:X:Count$CardCounters.TIME\nOracle:Text.";
const MUMMY: &str = "Name:Test Mummy\nManaCost:1\nTypes:Creature Zombie\nPT:2/2\nOracle:";
const SONG: &str = "Name:Test Death Song\nManaCost:0\nTypes:Kindred Enchantment Zombie\nOracle:";
const BEAR: &str =
    "Name:Test Moth\nManaCost:0\nTypes:Creature Insect\nPT:3/3\nK:Morph:0\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GATE, SPY, POST, MUMMY, SONG, BEAR], &[]),
        518,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn options(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::ZoneCast { card, .. } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn cr_205_3_must_be_a_creature_spell_of_that_subtype() {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Test Moon Door", "Forest", "Forest"]);
    let chosen = sc.card(A, Graveyard, "Test Mummy");
    sc.card(A, Graveyard, "Test Death Song");
    sc.card(A, Graveyard, "Test Moth");
    sc.card(B, Graveyard, "Test Mummy");
    sc.card(A, Hand, "Test Mummy");
    let mut s = Script::new(sc.build());
    assert_eq!(options(&s), [chosen]);
    s.cast("Test Mummy").pay().pass_all();
    assert_eq!(options(&s), [chosen]);
    s.pick("graveyard", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
        .pay()
        .pass_all();
    assert!(options(&s).is_empty());
}
#[test]
fn cr_401_5_the_replacement_top_card_stays_hidden_until_cast() {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Test Small Scope", "Forest", "Forest"]);
    sc.card(A, Library, "Test Mummy");
    let top = sc.card(A, Library, "Test Mummy");
    let mut s = Script::new(sc.build());
    assert_eq!(options(&s), [top]);
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("top", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
        assert!(player_view(&g.st, A).players[0].library_top.is_none());
        g.pay();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(player_view(&g.st, A).players[0].library_top.is_some());
        g.pass_all();
        assert!(options(g).is_empty());
        assert_eq!(g.count(|e| matches!(e, Event::ZoneCastChosen { .. })), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_708_4_face_down_spell_fits_but_printed_power_does_not() {
    let mut sc = setup();
    sc.cards(
        A,
        Battlefield,
        &["Test Small Scope", "Forest", "Forest", "Forest"],
    );
    let top = sc.card(A, Library, "Test Moth");
    let mut s = Script::new(sc.build());
    assert_eq!(options(&s), [top]);
    s.pick("down", |_, o| {
        matches!(
            o,
            OptionDesc::ZoneCast {
                face_down: Some(_),
                ..
            }
        )
    })
    .pay()
    .pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).face_down.is_some())
    );
}
#[test]
fn cr_118_9_the_alternative_price_has_its_own_source() {
    let mut sc = setup();
    let door = sc.card(A, Battlefield, "Test Moon Door");
    let source = sc.card(A, Battlefield, "Test Last Ship");
    sc.counters(source, card_model::CounterKind::TIME, 1);
    sc.cards(A, Graveyard, &["Test Mummy"; 2]);
    let mut s = Script::new(sc.build());
    assert!(options(&s).is_empty());
    s.pick("both",|_,o|matches!(o,OptionDesc::LimitedCast{source:id,route:PriceRoute::Zone{source:zone,..},..}if *id==source&&*zone==door)).pass_all();
    assert_eq!(s.st.used_play_rules.len(), 2);
    assert!(s.find(A, Battlefield, "Test Mummy").is_some());
}
#[test]
fn reject_unknown_limits_and_broader_subtype_filter() {
    for bad in [
        GATE.replace("Creature.Zombie+YouOwn", "Zombie.YouCtrl"),
        GATE.replace("Limit$ 1", "Limit$ 2"),
        SPY.replace("powerLE2", "powerLEX"),
        SPY.replace("MayLookAt$ You", "MayLookAt$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
