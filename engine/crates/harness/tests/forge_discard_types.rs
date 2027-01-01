//! D-347. See docs/rules-notes/d347-discard-types.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOSS: &str = "Name:Test Scraps\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
const FOX: &str =
    "Name:Test Pale Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nK:Cycling:0\nOracle:Text.";
const GLASS: &str = "Name:Test Glass\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const LAND: &str =
    "Name:Test Roaming Fields\nManaCost:no cost\nTypes:Land Creature Beast\nPT:2/2\nOracle:Text.";
const POST: &str = "Name:Test Scavenger\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Discarded | ValidCard$ Creature.OppOwn | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 T:Mode$ Discarded | ValidCard$ Land.OppCtrl | TriggerZones$ Battlefield | Execute$ GainTwo | TriggerDescription$ Text.\n\
 T:Mode$ Discarded | ValidCard$ Card.nonLand+nonCreature+OppOwn | TriggerZones$ Battlefield | Execute$ GainFour | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nSVar:GainTwo:DB$ GainLife | LifeAmount$ 2\nSVar:GainFour:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";

fn setup(post: &str, glass: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[post, TOSS, FOX, glass, LAND], &[]),
        347,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Scavenger");
    sc
}

#[test]
fn trigger_each_matching_ability_only_for_the_discarding_player() {
    for (target, card, gain) in [
        (B, "Test Pale Fox", 1),
        (B, "Forest", 2),
        (B, "Test Roaming Fields", 3),
        (B, "Test Glass", 4),
        (A, "Test Pale Fox", 0),
    ] {
        let mut sc = setup(POST, GLASS);
        sc.card(A, Hand, "Test Scraps");
        sc.card(target, Hand, card);
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, "Test Scavenger").unwrap();
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("an opponent discards a creature card")
                && words.contains("nonland noncreature card"),
            "{words}"
        );
        s.cast("Test Scraps").target_player(target).pay().pass_all();
        if gain == 3 {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![1, 0]));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            while !g.st.stack.is_empty() {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, 40 + gain);
        }
        assert_eq!(s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cycling_is_one_discard_of_another_card() {
    let post = POST.replace("Creature.OppOwn", "Card.Other+YouOwn");
    let mut sc = setup(&post, GLASS);
    sc.card(A, Hand, "Test Pale Fox");
    let mut s = Script::new(sc.build());
    s.activate("Test Pale Fox").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player: A, .. })),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Cycled { player: A, .. })), 1);
}

#[test]
fn discard_into_a_hidden_zone_cannot_disclose_a_negative_type_test() {
    for (dest, gain) in [
        ("Exile", 4),
        ("Library | Shuffle$ True", 0),
        ("Library | Shuffle$ True | Reveal$ True", 4),
    ] {
        let oracle = if dest.contains("Reveal") {
            "Reveal this card before shuffling it."
        } else {
            "Text."
        };
        let glass=GLASS.replace("Oracle:Text.", &format!("R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\nSVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ {dest}\nOracle:{oracle}"));
        let mut sc = setup(POST, &glass);
        sc.card(A, Hand, "Test Scraps");
        sc.card(B, Hand, "Test Glass");
        let mut s = Script::new(sc.build());
        s.cast("Test Scraps").target_player(B).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(gain > 0));
        if gain > 0 {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 40 + gain);
    }
}

#[test]
fn unsupported_filters_causes_and_conflicting_players_fail_closed() {
    for filter in [
        "Creature.OppOwn+YouCtrl",
        "Creature.OppOwn+Tapped",
        "Card.Self",
        "Creature.OppOwn | ValidCause$ SpellAbility.YouCtrl",
        "Land+Creature",
        "Creature.OppOwn | ValidPlayer$ You",
    ] {
        let card = POST.replace("Creature.OppOwn", filter);
        assert!(!forge_test_blockers(&card).is_empty(), "{filter}");
    }
}
