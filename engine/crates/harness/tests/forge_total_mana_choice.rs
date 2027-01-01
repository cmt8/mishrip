//! D-801. CR 202.3e, 603.6a, 608.2c–f, 701.23–24, 702.172a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SONG: &str = "Name:Test Paired Song\nManaCost:0\nTypes:Sorcery\nK:Spree\n\
 A:SP$ Charm | Choices$ Find,Return | MinCharmNum$ 1 | CharmNum$ 2\n\
 SVar:Find:DB$ ChangeZone | ModeCost$ 1 | Origin$ Library | Destination$ Graveyard | ChangeNum$ 1 | ChangeType$ Card | Mandatory$ True | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | ModeCost$ 1 | WithTotalCMC$ 4 | ChangeNum$ 2 | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const FIND: &str = "Name:Test Flock\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Find | TriggerDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeNum$ All | WithTotalCMC$ 3 | ChangeType$ Creature.YouCtrl\n\
 SVar:All:Count$ValidLibrary Creature.YouCtrl\nOracle:Text.";
const MILL: &str = "Name:Test Clockworks\nManaCost:0\nTypes:Creature Construct\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Dig | TriggerDescription$ Text.\n\
 SVar:Dig:DB$ Mill | NumCards$ 1 | Defined$ You | SubAbility$ Return\n\
 SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | WithTotalCMC$ 3 | ChangeNum$ All | Hidden$ True | AnyNumber$ True | ChangeType$ Artifact.Creature+YouOwn\n\
 SVar:All:Count$ValidGraveyard Artifact.Creature+YouOwn\nOracle:Text.";
const KILL: &str = "Name:Test End Flight\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ZERO: &str = "Name:Test Coil\nManaCost:X\nTypes:Artifact Creature Construct\nPT:0/1\nOracle:";
const ONE: &str = "Name:Test Bell\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TWO: &str = "Name:Test Door\nManaCost:2\nTypes:Artifact Creature Wall\nPT:1/2\nOracle:";
const THREE: &str =
    "Name:Test Gear\nManaCost:3\nTypes:Artifact Creature Construct\nPT:2/2\nOracle:";
const FIVE: &str = "Name:Test Beast\nManaCost:5\nTypes:Creature Beast\nPT:4/4\nOracle:";

fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[extra, KILL, ZERO, ONE, TWO, THREE, FIVE], &[]),
        801,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 3);
    }
    sc
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_702_172a_select_the_card_from_the_earlier_mode_and_enter_in_one_batch() {
    let mut sc = scene(SONG);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let spell = sc.card(A, Hand, "Test Paired Song");
    let first = sc.card(A, Library, "Test Gear");
    let second = sc.card(A, Graveyard, "Test Bell");
    sc.cards(A, Graveyard, &["Test Door", "Test Beast", "Forest"]);
    sc.card(B, Graveyard, "Test Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("total mana value 4 or less"), "{text}");
    s.cast("Test Paired Song")
        .pick(
            "both",
            |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==&[0,1]),
        )
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    pick(&mut s, first);
    let now = s.find(A, Graveyard, "Test Gear").unwrap();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 3);
    pick(&mut s, now);
    assert!(s.st.still_there(now));
    assert_eq!(s.options(), [OptionDesc::Card { card: second }]);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![1])).is_err());
    assert_eq!(s.st.state_hash(), before);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        pick(g, second);
        assert!(g.find(A, Battlefield, "Test Bell").is_some());
        assert!(g.find(A, Battlefield, "Test Gear").is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 21);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_701_23_one_private_search_including_zero_value_cards_or_no_selection() {
    for take in [false, true] {
        let mut sc = scene(FIND);
        let source = sc.card(A, Battlefield, "Test Flock");
        sc.card(A, Hand, "Test End Flight");
        let gear = sc.card(A, Library, "Test Gear");
        let zero = sc.card(A, Library, "Test Coil");
        sc.cards(A, Library, &["Test Door", "Test Beast"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("any number of") && text.contains("total mana value 3 or less"),
            "{text}"
        );
        s.cast("Test End Flight")
            .target_object(source)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 3);
        if take {
            pick(&mut s, gear);
            assert_eq!(s.options(), [OptionDesc::Card { card: zero }]);
            assert!(s.st.still_there(gear));
            pick(&mut s, zero);
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
            assert!(s.options().is_empty());
        }
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.battlefield.len(), if take { 2 } else { 0 });
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}

#[test]
fn cr_608_2c_the_milled_card_is_eligible_but_the_player_can_stop_early() {
    let mut sc = scene(MILL);
    sc.card(A, Hand, "Test Clockworks");
    sc.cards(A, Graveyard, &["Test Bell", "Test Door", "Test Coil"]);
    sc.card(A, Library, "Test Gear");
    let mut s = Script::new(sc.build());
    s.cast("Test Clockworks").pass_all().pass_all();
    let gear = s.find(A, Graveyard, "Test Gear").unwrap();
    assert_eq!(s.options().len(), 3);
    pick(&mut s, gear);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Battlefield, "Test Gear").is_some());
    assert!(s.find(A, Graveyard, "Test Coil").is_some());
}

#[test]
fn incompatible_counts_zones_and_selection_flags_stay_blocked() {
    for bad in [
        FIND.replace("Count$ValidLibrary Creature", "Count$ValidLibrary Artifact"),
        FIND.replace("WithTotalCMC$ 3", "WithTotalCMC$ Three"),
        FIND.replace("WithTotalCMC$ 3", "WithTotalCMC$ 3 | DifferentNames$ True"),
        MILL.replace("AnyNumber$ True", "AnyNumber$ False"),
        SONG.replace("Hidden$ True", "Hidden$ True | Mandatory$ True"),
        SONG.replace("Creature.YouOwn", "Creature.OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
