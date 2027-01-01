//! D-2456. CR 202.3, 400.7, 608.2b,h, 701.22a and 708.2.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Ripple";
const RIPPLE: &str = "Name:Trial Ripple
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SubAbility$ Check | SpellDescription$ Text.
SVar:Check:DB$ Scry | ScryNum$ 1 | ConditionDefined$ Targeted | ConditionPresent$ Card.cmcLE2 | ConditionCompare$ EQ1
Oracle:Recall one target creature. If its mana value was 2 or less, scry 1.";
const SMALL: &str = "Name:Trial Cub\nManaCost:1 G\nTypes:Creature Bear\nPT:1/2\nOracle:Text.";
const BIG: &str = "Name:Trial Ox\nManaCost:2 G\nTypes:Creature Ox\nPT:2/4\nOracle:Text.";
const VARIABLE: &str = "Name:Trial Cat\nManaCost:X G\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const REMOVE: &str = "Name:Trial End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(RIPPLE), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RIPPLE, SMALL, BIG, VARIABLE, REMOVE], &[]),
        2456,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn use_mana_value_before_return_even_for_a_face_down_expensive_card() {
    for (name, hidden, yes) in [
        ("Trial Cub", false, true),
        ("Trial Ox", false, false),
        ("Trial Ox", true, true),
        ("Trial Cat", false, true),
    ] {
        let mut sc = scene();
        let old = sc.card(B, Battlefield, name);
        if hidden {
            sc.st.objects.get_mut(&old).unwrap().face_down = Some(FaceDown::Manifest);
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
        assert!(
            text.contains("if its mana value was 2 or less") && text.contains("scry 1"),
            "{text}"
        );
        s.cast(NAME).target_object(old).pay().pass_all();
        let new = s.find(B, Hand, name).unwrap();
        assert_ne!(old, new);
        assert_eq!(s.kind() == ChoiceKind::ScryBottom, yes);
        if yes {
            assert_eq!(s.who(), A);
            assert!(player_view(&s.st, B).decision.is_none());
            assert!(player_view(&s.st, B).revealed.is_empty());
            let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut copy] {
                g.respond(Response::Pick(vec![]));
                assert_eq!(g.kind(), ChoiceKind::Priority);
            }
            assert_eq!(s.st.state_hash(), copy.st.state_hash());
        }
        assert!(player_view(&s.st, A).revealed.is_empty());
    }
}
#[test]
fn illegal_target_stops_the_scry_but_a_returned_token_still_qualifies() {
    for token in [true, false] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Trial Cub");
        sc.st.objects.get_mut(&id).unwrap().is_token = token;
        sc.card(A, Hand, "Trial End");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(id).pay();
        if !token {
            s.cast("Trial End").target_object(id).pay().pass_all();
        }
        s.pass_all();
        if token {
            assert_eq!(s.kind(), ChoiceKind::ScryBottom);
            s.respond(Response::Pick(vec![]));
        } else {
            assert!(s.find(B, Graveyard, "Trial Cub").is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(B, Hand, "Trial Cub").is_none());
    }
}
#[test]
fn mismatched_values_current_tense_and_unrelated_zones_stay_blocked() {
    for bad in [
        RIPPLE.replace("cmcLE2", "cmcLE4"),
        RIPPLE.replace("mana value was", "mana value is"),
        RIPPLE.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        RIPPLE.replace("Destination$ Hand", "Destination$ Exile"),
        RIPPLE.replace("Card.cmcLE2", "Card.cmcGE2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
