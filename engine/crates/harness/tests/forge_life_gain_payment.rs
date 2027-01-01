//! D-593. See docs/rules-notes/d593-life-gain-payment.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Healing Lamp";
const LAMP: &str = "Name:Test Healing Lamp\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Decide | TriggerDescription$ Text.\n\
 SVar:Decide:DB$ ChooseNumber | Defined$ You | Min$ 0 | Max$ Y | ListTitle$ How much? | AILogic$ OptionalDraw | SubAbility$ Draw\n\
 SVar:Draw:DB$ Draw | Defined$ You | NumCards$ X | UnlessCost$ X | UnlessPayer$ You | UnlessSwitched$ True\n\
 SVar:Y:TriggerCount$LifeAmount\nSVar:X:Count$ChosenNumber\n\
 Oracle:Whenever you gain life, you may pay {X}, where X is less than or equal to the amount of life you gained. If you do, draw X cards.";
const HEAL: &str = "Name:Test Healing Mist\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Healing Dance\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Heal | Description$ Text.\n\
 SVar:Heal:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\nSVar:X:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const LIMITED: &str = "Name:Test Healing Grove\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ W | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Lamp Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAMP, HEAL, DOUBLE, LIMITED, BREAK], &[]),
        593,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Healing Grove");
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(A, Hand, &["Test Healing Mist"; 2]);
    sc.card(B, Hand, "Test Lamp Break");
    sc
}
fn pay(s: &mut Script, max: u32) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
}
#[test]
fn bound_the_payment_by_actual_gain_and_usable_mana() {
    for (available, double, max, x) in [
        (5, false, 3, 2),
        (2, false, 2, 2),
        (5, true, 5, 4),
        (0, false, 0, 0),
    ] {
        let mut sc = scene(available);
        if double {
            sc.card(A, Battlefield, "Test Healing Dance");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("you may pay {X}")
                && text.contains("life you gained")
                && text.contains("draw X cards"),
            "{text}"
        );
        s.cast("Test Healing Mist").pay().pass_all().pass_all();
        pay(&mut s, max);
        assert!(player_view(&s.st, B).decision.is_none());
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.x(x).pay();
            assert_eq!(g.st.player(A).drawn_this_turn, x);
            assert_eq!(g.st.player(A).life, if double { 46 } else { 43 });
            assert!(
                !g.st
                    .object(g.find(A, Battlefield, "Test Healing Grove").unwrap())
                    .tapped
            );
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&o| g.st.object(o).tapped)
                    .count(),
                x as usize
            );
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn source_departure_does_not_remove_the_payment() {
    let mut s = Script::new(scene(3).build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Healing Mist").pay().pass_all();
    s.pass()
        .cast("Test Lamp Break")
        .target_object(id)
        .pass_all()
        .pass_all();
    pay(&mut s, 3);
    s.x(3).pay();
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
}
#[test]
fn declining_a_first_offer_leaves_a_fresh_choice_for_the_next_gain() {
    let mut s = Script::new(scene(6).build());
    s.cast("Test Healing Mist").pay().pass_all().pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    s.cast("Test Healing Mist").pay().pass_all().pass_all();
    pay(&mut s, 3);
    s.x(1).pay();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn reject_unlinked_bounds_payers_and_amounts() {
    for bad in [
        LAMP.replace("LifeGained", "LifeLost"),
        LAMP.replace("Min$ 0", "Min$ 1"),
        LAMP.replace("TriggerCount$LifeAmount", "Count$YourLifeTotal"),
        LAMP.replace("UnlessCost$ X", "UnlessCost$ 1"),
        LAMP.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        LAMP.replace("NumCards$ X", "NumCards$ 2"),
        LAMP.replace("ChosenNumber", "xPaid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
