//! D-570. See docs/rules-notes/d570-revealed-abilities.md.
use card_model::{CounterKind::PlusOne, ManaType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Watchful Kit";
const WATCH: &str = "Name:Test Watchful Kit\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ Player | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Fox.TopLibrary+YouCtrl+nonLand | AffectedZone$ Library | MayPlay$ True | Description$ Text.\n\
S:Mode$ Continuous | TopCardOfLibraryIs$ Fox | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Fox.TopLibrary+YouCtrl | GainsAbilitiesOfZones$ Library | Description$ Text.\nOracle:Text.";
const REED: &str = "Test Reed Fox";
const FOX: &str = "Name:Test Reed Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\nK:Flying\nA:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SPRING: &str = "Test Spring Fox";
const MANA: &str = "Name:Test Spring Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Pick\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Stone\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, FOX, MANA, DROP, STONE], &[]),
        570,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn donors(s: &Script, receiver: ObjectId) -> Vec<u32> {
    chars(&s.st, receiver)
        .abilities
        .iter()
        .filter_map(|a| a.gained_from)
        .collect()
}
#[test]
fn cr_113_7a_changing_the_top_does_not_undo_an_activation() {
    let mut sc = scene(WATCH);
    let kit = sc.card(A, Battlefield, NAME);
    sc.card(B, Library, SPRING);
    let donor = sc.card(A, Library, REED);
    sc.card(A, Hand, "Test Pick");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(kit)).join(" ");
    assert!(
        words.contains("activated abilities of the top card") && words.contains("Fox card"),
        "{words}"
    );
    assert!(chars(&s.st, kit).keywords.is_empty());
    assert_eq!(donors(&s, kit), [donor.0]);
    s.activate(NAME).pay().cast("Test Pick").pay().pass_all();
    assert!(donors(&s, kit).is_empty());
    s.pass_all();
    assert_eq!(s.st.object(kit).counters_of(PlusOne), 1);
}
#[test]
fn cr_401_5_the_next_top_card_gives_no_abilities_until_payment_finishes() {
    let mut sc = scene(WATCH);
    let kit = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Forest");
    let next = sc.card(A, Library, SPRING);
    let first = sc.card(A, Library, REED);
    let mut s = Script::new(sc.build());
    assert_eq!(donors(&s, kit), [first.0]);
    s.cast(REED);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(donors(g, kit).is_empty());
        for viewer in [A, B] {
            let view = player_view(&g.st, viewer);
            assert!(view.players[0].library_top.is_none());
            assert!(
                view.battlefield
                    .iter()
                    .find(|o| o.id == kit)
                    .unwrap()
                    .granted
                    .is_empty()
            );
        }
        g.pay();
        assert_eq!(donors(g, kit), [next.0]);
        assert_eq!(
            player_view(&g.st, B).players[0]
                .library_top
                .as_ref()
                .unwrap()
                .id,
            next
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_601_2a_the_donor_cannot_fund_itself_once_it_has_moved() {
    let mut sc = scene(WATCH);
    sc.card(A, Battlefield, NAME);
    let top = sc.card(A, Library, SPRING);
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card}if *card==top)));
    s.tap(NAME, ManaType::Green);
    s.cast(SPRING).pay().pass_all();
    assert!(s.find(A, Battlefield, SPRING).is_some());
}
#[test]
fn cr_401_5_casting_a_different_card_keeps_the_revealed_mana_ability() {
    let mut sc = scene(WATCH);
    let kit = sc.card(A, Battlefield, NAME);
    let donor = sc.card(A, Library, SPRING);
    sc.card(A, Hand, REED);
    let mut s = Script::new(sc.build());
    s.cast(REED).pay().pass_all();
    assert_eq!(donors(&s, kit), [donor.0]);
    assert!(s.st.object(kit).tapped);
}
#[test]
fn cr_613_1f_multiple_card_types_may_supply_an_ability() {
    let source = WATCH
        .replace(
            "TopCardOfLibraryIs$ Fox",
            "TopCardOfLibraryIs$ Artifact,Creature",
        )
        .replace(
            "GainsAbilitiesOf$ Fox.TopLibrary+YouCtrl",
            "GainsAbilitiesOf$ Artifact.TopLibrary+YouCtrl,Creature.TopLibrary+YouCtrl",
        );
    let mut sc = scene(&source);
    let kit = sc.card(A, Battlefield, NAME);
    let donor = sc.card(A, Library, "Test Stone");
    let mut s = Script::new(sc.build());
    assert_eq!(donors(&s, kit), [donor.0]);
    s.tap(NAME, ManaType::Red);
    assert!(s.st.object(kit).tapped);
}
#[test]
fn private_or_mismatched_top_card_conditions_are_blocked() {
    for bad in [
        WATCH.replace("MayLookAt$ Player", "MayLookAt$ You"),
        WATCH.replace("TopCardOfLibraryIs$ Fox", "TopCardOfLibraryIs$ Creature"),
        WATCH.replace("GainsAbilitiesOf$ Fox", "GainsAbilitiesOf$ Artifact"),
        WATCH.replace(
            "MayLookAt$ Player",
            "MayLookAt$ Player | Condition$ PlayerTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
