//! D-611. See docs/rules-notes/d611-moved-target.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Meadow Slime";
const FEED: &str = "Name:Test Meadow Slime\nManaCost:2\nTypes:Creature Ooze\nPT:2/2\n\
 A:AB$ ChangeZone | Cost$ G | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SubAbility$ Count | SpellDescription$ Text.\n\
 SVar:Count:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ Targeted | ConditionPresent$ Creature | ConditionCompare$ EQ1 | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 1 | ConditionDefined$ Targeted | ConditionPresent$ Creature | ConditionCompare$ EQ1\n\
 Oracle:{G}: Exile target card from a graveyard. If it was a creature card, put a +1/+1 counter on Test Meadow Slime and you gain 1 life.";
const BOUNCE: &str = "Name:Test Mist Rise\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent.nonLand | SubAbility$ Spread | SpellDescription$ Text.\n\
 SVar:Spread:DB$ Proliferate | ConditionDefined$ Targeted | ConditionPresent$ Card.cmcLE3\n\
 Oracle:Return target nonland permanent to its owner's hand. If that permanent had mana value 3 or less, proliferate.";
const KILL: &str = "Name:Test Deep Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Tall Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/1\nOracle:";
const BEAR: &str = "Name:Test Tall Bear\nManaCost:4\nTypes:Creature Bear\nPT:4/4\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FEED, BOUNCE, KILL, FOX, BEAR], &[]),
        611,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest", "Forest"]);
    sc.cards(A, Hand, &["Test Mist Rise", "Test Deep Mist"]);
    sc
}
#[test]
fn the_card_in_the_graveyard_supplies_both_conditional_instructions() {
    for (owner, name, count) in [
        (A, "Test Tall Fox", 1),
        (B, "Test Tall Bear", 1),
        (B, "Island", 0),
    ] {
        let mut sc = scene();
        let old = sc.card(owner, Graveyard, name);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("If it was a creature card, put a +1/+1 counter on this creature and you gain 1 life."),
            "{text}"
        );
        s.activate(NAME).target_object(old).pay().pass_all();
        assert!(s.find(owner, Exile, name).is_some());
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), count);
        assert_eq!(s.st.player(A).life, 40 + count as i32);
    }
}
#[test]
fn losing_a_target_stops_the_whole_ability_but_losing_the_source_still_allows_life_gain() {
    for removed in [true, false] {
        let mut sc = scene();
        let old = sc.card(B, Graveyard, "Test Tall Fox");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, NAME).unwrap();
        s.activate(NAME).target_object(old).pay();
        if removed {
            s.cast("Test Deep Mist").target_object(id);
        } else {
            s.activate(NAME).target_object(old).pay();
        }
        s.pass_all();
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 41);
            assert!(g.find(B, Exile, "Test Tall Fox").is_some());
            if !removed {
                assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
            }
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_departed_permanent_can_authorize_proliferation_without_exposing_the_card_in_hand() {
    for (name, yes) in [("Test Tall Fox", true), ("Test Tall Bear", false)] {
        let mut sc = scene();
        let old = sc.card(B, Battlefield, name);
        let marker = sc.card(A, Battlefield, "Test Tall Bear");
        sc.counters(marker, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, "Test Mist Rise").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("if that permanent had mana value 3 or less"),
            "{text}"
        );
        s.cast("Test Mist Rise").target_object(old).pass_all();
        assert!(s.find(B, Hand, name).is_some());
        assert!(player_view(&s.st, A).revealed.is_empty());
        if yes {
            assert_eq!(s.kind(), ChoiceKind::Proliferate);
            s.pick("grow", |_, o| *o == OptionDesc::Card { card: marker });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.object(marker).counters_of(CounterKind::PlusOne),
            1 + u32::from(yes)
        );
    }
}
#[test]
fn a_live_test_or_another_kind_of_object_stays_blocked() {
    for bad in [
        FEED.replace("it was", "it is"),
        FEED.replace("ConditionPresent$ Creature", "ConditionPresent$ Artifact"),
        FEED.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        BOUNCE.replace("had mana value 3", "had mana value 4"),
        BOUNCE.replace("cmcLE3", "cmcGE3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
