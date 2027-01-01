//! D-1069. Replacing a gain with zero preserves the ordering choice.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, players::can_gain_life,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NONE: &str = "Name:Test Quiet Ravine\nManaCost:2\nTypes:Enchantment\n\
R:Event$ GainLife | ActiveZones$ Battlefield | Prevent$ True | AILogic$ NoLife | Description$ Text.\n\
Oracle:If a player would gain life, that player gains no life instead.";
const DOUBLE: &str = "Name:Test Soft Echo\nManaCost:1\nTypes:Artifact\n\
R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const LIFE: &str = "Name:Test Rich Water\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const LEECH: &str = "Name:Test Ravine Leech\nManaCost:1\nTypes:Creature Leech\nPT:1/1\nK:Lifelink\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn scene(replace: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[replace, DOUBLE, LIFE, LEECH], &[]),
        1069,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Quiet Ravine");
    sc.card(A, Hand, "Test Rich Water");
    sc
}
#[test]
fn choosing_zero_first_leaves_no_gain_to_double() {
    let mut sc = scene(NONE);
    sc.card(B, Battlefield, "Test Soft Echo");
    let mut s = Script::new(sc.build());
    let card = s.find(A, Battlefield, "Test Quiet Ravine").unwrap();
    assert_eq!(
        rules_text(s.st.card_def(card)),
        ["If a player would gain life, that player gains no life instead."]
    );
    assert!(can_gain_life(&s.st, B));
    s.cast("Test Rich Water").target_player(B).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    assert!(player_view(&s.st, A).decision.is_none());
    assert_eq!(s.options().len(), 2);
    let saved = save_json(&s.st);
    for first in [0, 1] {
        let mut s = Script::new(load_json(&saved).unwrap());
        s.respond(Response::Pick(vec![first]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(B).life_gained_this_turn, 0);
        assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
        assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), first + 1);
    }
}
#[test]
fn lifelink_damage_still_happens_and_player_filters_hold() {
    for (extra, total) in [("", 40), (" | ValidPlayer$ Opponent", 43)] {
        let mut sc = scene(&NONE.replace("Prevent$ True", &format!("Prevent$ True{extra}")));
        sc.card(A, Battlefield, "Test Ravine Leech");
        let mut s = Script::new(sc.build());
        s.activate("Test Ravine Leech")
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!((s.st.player(A).life, s.st.player(B).life), (total, 37));
        assert_eq!(s.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
        s.cast("Test Rich Water").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, 37);
    }
}
#[test]
fn require_a_single_unconditional_replacement_in_the_right_zone() {
    for bad in [
        NONE.replace("Battlefield", "Graveyard"),
        NONE.replace("True", "False"),
        NONE.replace("True", "True | ReplaceWith$ More"),
        NONE.replace("True", "True | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
