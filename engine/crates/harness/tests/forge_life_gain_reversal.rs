//! D-2169. See docs/rules-notes/d2169-gain-into-life-loss.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const INVERT: &str = "Name:Test Bitter Dew\nManaCost:1\nTypes:Enchantment\n\
R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ReplaceWith$ Change | Description$ Text.\n\
SVar:Change:DB$ LoseLife | Defined$ ReplacedPlayer | LifeAmount$ Size\n\
SVar:Size:ReplaceCount$LifeGained\nOracle:Text.";
const DOUBLE_GAIN: &str = "Name:Test Sweet Dew\nManaCost:1\nTypes:Artifact\n\
R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const DOUBLE_LOSS: &str = "Name:Test Bitter Sun\nManaCost:1\nTypes:Artifact\n\
R:Event$ LifeReduced | ActiveZones$ Battlefield | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
const NEVER: &str = "Name:Test Still Dew\nManaCost:0\nTypes:Artifact\nS:Mode$ CantGainLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const LIFE: &str = "Name:Test Dew Drop\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LEECH: &str = "Name:Test Bitter Leech\nManaCost:1\nTypes:Creature Leech\nPT:1/1\nK:Lifelink\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[INVERT, DOUBLE_GAIN, DOUBLE_LOSS, NEVER, LIFE, LEECH], &[]),
        2169,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Bitter Dew");
    sc.card(A, Hand, "Test Dew Drop");
    sc
}
#[test]
fn cr_616_1_the_affected_player_orders_gain_replacements_before_any_loss_modifiers() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Sweet Dew");
    sc.card(A, Battlefield, "Test Bitter Sun");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Bitter Dew").unwrap();
    assert_eq!(
        rules_text(s.st.card_def(id)),
        ["If an opponent would gain life, that player loses that much life instead."]
    );
    s.cast("Test Dew Drop").target_player(B).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    assert!(player_view(&s.st, A).decision.is_none());
    assert_eq!(s.options().len(), 2);
    let save = save_json(&s.st);
    for (first, loss) in [(0, 6), (1, 12)] {
        let mut g = Script::new(load_json(&save).unwrap());
        g.respond(Response::Pick(vec![first]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.player(B).life, 40 - loss);
        assert_eq!(g.st.player(B).life_gained_this_turn, 0);
        assert_eq!(g.st.player(B).life_lost_this_turn, loss as u32);
        assert_eq!(g.count(|e| matches!(e, Event::LifeChanged { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Replaced { .. })), first + 2);
    }
}
#[test]
fn cr_614_17c_prohibited_gains_cannot_turn_into_loss_and_your_gains_are_unchanged() {
    for p in [A, B] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Still Dew");
        let mut s = Script::new(sc.build());
        s.cast("Test Dew Drop").target_player(p).pass_all();
        assert_eq!(s.st.player(A).life, if p == A { 43 } else { 40 });
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 0);
    }
}
#[test]
fn cr_702_15_lifelink_causes_equal_loss_without_an_extra_damage_event() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Bitter Leech");
    let mut s = Script::new(sc.build());
    s.pass()
        .activate("Test Bitter Leech")
        .target_player(A)
        .pay()
        .pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (37, 37));
    assert_eq!(s.st.player(B).life_gained_this_turn, 0);
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
}
#[test]
fn unsupported_sources_amounts_and_recipients_remain_blocked() {
    for bad in [
        INVERT.replace("ReplacedPlayer", "You"),
        INVERT.replace("LifeAmount$ Size", "LifeAmount$ 1"),
        INVERT.replace("LifeAmount$ Size", "LifeAmount$ Size | SubAbility$ More"),
        INVERT.replace("ReplaceCount$LifeGained", "ReplaceCount$LifeGained/Twice"),
        INVERT.replace(
            "Opponent |",
            "Opponent | ValidSource$ SpellAbility | SourceController$ True |",
        ),
        INVERT.replace("Battlefield", "Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
