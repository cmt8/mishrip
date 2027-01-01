//! D-1772. Spell characteristics after an attempted counter.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Frostfall";
const DENY: &str = "Name:Test Frostfall\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.Creature | SubAbility$ Bonus | SpellDescription$ Text.\n\
SVar:Bonus:DB$ RingTemptsYou | ConditionDefined$ Targeted | ConditionPresent$ Spell.Legendary\nOracle:Text.";
const STOP: &str = "Name:Test Other Snow\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:U\nTypes:Legendary Creature Fox\nPT:1/2\nOracle:Text.";
const BACK: &str = "Name:Test Ice Path\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ice Giant\nManaCost:0\nTypes:Legendary Creature Giant\nPT:3/1\nOracle:";
const WALKER: &str = "Name:Test Cold Sage\nManaCost:U\nTypes:Legendary Planeswalker Ajani\nLoyalty:2\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup(fox: &str, deny: &str, target: &str) -> (Script, String) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[deny, STOP, fox, BACK, WALKER], &[]),
        1772,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.card(A, Battlefield, "Island");
    sc.cards(A, Hand, &[target, "Test Other Snow"]);
    let stop = sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(stop)).join(" ");
    if target == "Test Ice Path" {
        s.cast_face("Test Ice Giant");
    } else {
        s.cast(target);
    }
    let id = s.st.stack.last().unwrap().id;
    s.pay().pass().cast(NAME).target_object(id).pay();
    (s, words)
}
fn tempted(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Tempted { player: B, .. }))
}
#[test]
fn a_legal_legendary_target_counts_whether_countered_or_not() {
    for legendary in [false, true] {
        for cant in [false, true] {
            let mut fox = FOX.to_string();
            if !legendary {
                fox = fox.replace("Legendary ", "");
            }
            if cant {
                fox=fox.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:");
            }
            let (mut s, words) = setup(&fox, DENY, "Test Snow Fox");
            assert!(
                words.contains("If it was a legendary spell, the Ring tempts you"),
                "{words}"
            );
            s.pass_all();
            assert_eq!(tempted(&s), usize::from(legendary));
            assert_eq!(s.st.stack.len(), usize::from(cant));
            if cant {
                s.pass_all();
            }
            assert_eq!(s.find(A, Battlefield, "Test Snow Fox").is_some(), cant);
        }
    }
}
#[test]
fn use_the_cast_face_even_though_the_front_face_is_back_in_the_graveyard() {
    let (mut s, _) = setup(FOX, DENY, "Test Ice Path");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(A, Graveyard, "Test Ice Path").is_some());
        assert_eq!(tempted(g), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn an_illegal_sole_target_means_no_follow_up() {
    let (mut s, _) = setup(FOX, DENY, "Test Snow Fox");
    s.pass()
        .cast("Test Other Snow")
        .target("Test Snow Fox")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(tempted(&s), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn spell_type_and_subtype_can_both_be_required_for_a_scry() {
    let deny = DENY
        .replace("Card.Creature", "Card.Blue")
        .replace("RingTemptsYou", "Scry | ScryNum$ 1")
        .replace("Spell.Legendary", "Spell.Ajani+Planeswalker");
    for target in ["Test Snow Fox", "Test Cold Sage"] {
        let (mut s, text) = setup(FOX, &deny, target);
        assert!(text.contains("an Ajani planeswalker spell"), "{text}");
        s.pass_all();
        if target == "Test Cold Sage" {
            assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ScryBottom));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, target).is_some());
    }
}
#[test]
fn reject_unrelated_targets_and_conditions_beyond_spell_characteristics() {
    for bad in [
        DENY.replace("Spell.Legendary", "Spell.YouCtrl"),
        DENY.replace("Spell.Legendary", "Spell.Legendary,Card"),
        DENY.replace("TargetType$ Spell", "TargetType$ Activated"),
        DENY.replace("TargetType$ Spell", "TargetType$ Spell | TargetMin$ 0"),
        DENY.replace("RingTemptsYou", "Draw | ValidTgts$ Player"),
        DENY.replace("ConditionDefined$ Targeted", "ConditionDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
