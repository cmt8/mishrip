//! D-1095. A printed creature-type list limits the choice, not its later uses.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND:&str="Name:Test Narrow Crossing
ManaCost:no cost
Types:Land
K:ETBReplacement:Other:List
SVar:List:DB$ ChooseType | Defined$ You | Type$ Creature | ValidTypes$ Bird,Time Lord,Frog | SpellDescription$ Text.
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.
A:AB$ Mana | Cost$ T | Produced$ Any | RestrictValid$ Spell.ChosenType,Activated.ChosenType | SpellDescription$ Text.
Oracle:Choose Bird, Time Lord, or Frog. Spend colored mana only on spells or sources of the chosen type.";
const BANNER:&str="Name:Test Narrow Banner
ManaCost:0
Types:Artifact
K:ETBReplacement:Other:List
SVar:List:DB$ ChooseType | Defined$ You | Type$ Creature | ValidTypes$ Bird,Time Lord,Frog | SpellDescription$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent.ChosenType+YouCtrl | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ GainLife | LifeAmount$ 2
A:AB$ ChangeZone | Cost$ T Sac<1/CARDNAME> | ValidTgts$ Card.ChosenType+YouOwn | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.
Oracle:Choose Bird, Time Lord, or Frog. Watch permanents of the chosen type and recover cards of the chosen type.";
const BIRD: &str = "Name:Test Narrow Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Cycling:U\nA:AB$ GainLife | Cost$ U | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FROG: &str = "Name:Test Narrow Frog\nManaCost:G\nTypes:Creature Frog\nPT:1/2\nK:Cycling:G\nA:AB$ GainLife | Cost$ G | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Narrow Mask\nManaCost:W\nTypes:Kindred Artifact Bird\nOracle:Text.";
const SHIFT: &str = "Name:Test Narrow Shift\nManaCost:R\nTypes:Creature Shapeshifter\nPT:2/1\nK:Changeling\nOracle:Changeling";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, BANNER, BIRD, FROG, MASK, SHIFT], &[]),
        1095,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn choose(s: &mut Script, name: &str) {
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: card_model::ChoiceOf::CreatureType,
            ..
        }
    ));
    assert_eq!(
        s.options()
            .iter()
            .map(|o| match o {
                OptionDesc::CreatureType { name } => name.name(),
                _ => panic!("unexpected option {o:?}"),
            })
            .collect::<Vec<_>>(),
        ["Bird", "Time Lord", "Frog"]
    );
    s.pick(
        "choose a listed type",
        |_, o| matches!(o,OptionDesc::CreatureType{name:n} if n.name()==name),
    );
}
#[test]
fn printed_order_and_membership_are_independent_of_the_deck_and_survive_a_save() {
    let mut sc = scene();
    let land = sc.card(A, Hand, "Test Narrow Crossing");
    sc.cards(
        A,
        Hand,
        &[
            "Test Narrow Frog",
            "Test Narrow Frog",
            "Test Narrow Bird",
            "Test Narrow Mask",
            "Test Narrow Shift",
        ],
    );
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(land)).join(" ");
    assert!(
        words.contains("choose Bird, Time Lord or Frog")
            && words.contains("cast spells of the chosen type")
            && words.contains("abilities of sources of the chosen type"),
        "{words}"
    );
    s.pick(
        "play",
        |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
    );
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        choose(game, "Bird");
        assert!(game.can_cast("Test Narrow Bird"));
        assert!(game.can_cast("Test Narrow Mask"));
        assert!(game.can_cast("Test Narrow Shift"));
        assert!(!game.can_cast("Test Narrow Frog"));
        game.cast("Test Narrow Mask").pay().pass_all();
        assert!(game.find(A, Battlefield, "Test Narrow Mask").is_some());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn activations_check_the_source_in_its_actual_zone() {
    for zone in [Hand, Battlefield] {
        let mut sc = scene();
        let land = sc.card(A, Hand, "Test Narrow Crossing");
        let bird = sc.card(A, zone, "Test Narrow Bird");
        let frog = sc.card(A, zone, "Test Narrow Frog");
        let mut s = Script::new(sc.build());
        s.pick(
            "play",
            |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
        );
        choose(&mut s, "Frog");
        let offered = |id| {
            s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
        };
        assert!(!offered(bird));
        assert!(offered(frog));
        s.activate("Test Narrow Frog").pay().pass_all();
        if zone == Hand {
            assert!(s.find(A, Graveyard, "Test Narrow Frog").is_some());
            assert!(s.find(A, Hand, "Forest").is_some());
        } else {
            assert_eq!(s.st.player(A).life, 43);
        }
    }
}
#[test]
fn linked_trigger_and_target_use_the_same_type_after_sacrificing_the_chooser() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Narrow Banner", "Test Narrow Mask", "Test Narrow Frog"],
    );
    sc.cards(A, Battlefield, &["Plains", "Forest"]);
    let bird = sc.card(A, Graveyard, "Test Narrow Bird");
    sc.card(A, Graveyard, "Test Narrow Frog");
    sc.card(B, Graveyard, "Test Narrow Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Narrow Banner").pass_all();
    choose(&mut s, "Bird");
    s.cast("Test Narrow Frog").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Narrow Mask").pay().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.activate("Test Narrow Banner");
    assert_eq!(s.options().len(), 1);
    s.target_object(bird).pay();
    assert!(s.find(A, Graveyard, "Test Narrow Banner").is_some());
    s.pass_all();
    assert!(s.find(A, Hand, "Test Narrow Bird").is_some());
}
#[test]
fn reject_empty_duplicate_unknown_and_ambiguous_lists() {
    for names in [
        "Bird,Bird",
        "Bird,,Frog",
        "Bird,Forest",
        "Unknown",
        "Bird,Frog | InvalidTypes$ Bird",
        "Bird,Frog | Defined$ Opponent",
    ] {
        let bad = LAND.replace("Bird,Time Lord,Frog", names);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
