//! D-1430. See docs/rules-notes/d1430-first-target-activation.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Plum Archive\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ ReduceCost | Type$ Ability | ValidSpell$ Activated.YouCtrl | ValidCard$ Card | ValidTarget$ Creature.YouCtrl+inZoneBattlefield | Activator$ You.Active | CheckSVar$ Steps | SVarCompare$ LE1 | Amount$ 3 | Description$ Text.\n\
 SVar:Steps:Count$ThisTurnActivated_Activated.YouCtrl+IsTargeting Valid Creature.YouCtrl~inZoneBattlefield\n\
 T:Mode$ BecomesTargetOnce | ValidSource$ Activated | ValidTarget$ Creature.YouCtrl+inZoneBattlefield | ActivationLimit$ 1 | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const BELL: &str = "Name:Test Plum Bell\nManaCost:0\nTypes:Artifact\nA:AB$ Tap | Cost$ 3 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Plum Bell";
const FREE: &str = "Name:Test Plum Drum\nManaCost:0\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Plum Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nOracle:";
const STOP: &str = "Name:Test Plum Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
const TAP: &str = "Name:Test Plum Peace\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Plum Shield\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | ValidTarget$ Fox.YouCtrl+inZoneBattlefield | Activator$ Player.Opponent | Type$ Ability | Amount$ 2 | Description$ Text.\nOracle:Protect a target you control.";
const TOOL: &str =
    "Name:Test Plum Tool\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:3\nOracle:Equip {3}";
const COPY: &str = "Name:Test Plum Glass\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Echo | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Echo:AB$ CopySpellAbility | Cost$ 1 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
 Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {1}. If you do, copy that ability. You may choose new targets for the copy.";
fn scene(bell: &str, n: usize) -> (Scenario, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, bell, FREE, FOX, STOP, TAP, TAX, TOOL, COPY], &[]),
        1430,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &vec!["Island"; n]);
    let bell = sc.card(A, Battlefield, NAME);
    let own = sc.card(A, Battlefield, "Test Plum Fox");
    let other = sc.card(B, Battlefield, "Test Plum Fox");
    (sc, bell, own, other)
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
}
#[test]
fn only_payable_targets_and_draw_survives_an_ability_counter() {
    let (mut sc, bell, own, other) = scene(BELL, 0);
    let id = sc.card(A, Battlefield, "Test Plum Archive");
    sc.card(A, Hand, "Test Plum Silence");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("costs {3} less")
            && text.contains("one or more creatures")
            && text.contains("only once each turn"),
        "{text}"
    );
    assert!(can(&s, bell));
    s.activate(NAME);
    assert!(offered(&s, own));
    assert!(!offered(&s, other));
    s.target_object(own).pay();
    assert_eq!(s.st.stack.len(), 2);
    let first = s.st.stack[0].id;
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Plum Silence")
            .target_object(first)
            .pay()
            .pass_all()
            .pass_all();
        assert!(g.st.stack.is_empty());
        assert!(!g.st.object(own).tapped);
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        assert!(!can(g, bell));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn free_earlier_activation_counts_before_reducer_arrives_only_for_a_matching_target() {
    for mine in [false, true] {
        let (mut sc, bell, own, other) = scene(BELL, 0);
        sc.card(A, Battlefield, "Test Plum Drum");
        sc.card(A, Hand, "Test Plum Archive");
        let mut s = Script::new(sc.build());
        s.activate("Test Plum Drum")
            .target_object(if mine { own } else { other })
            .pay()
            .pass_all();
        s.cast("Test Plum Archive").pay().pass_all();
        assert_eq!(can(&s, bell), !mine);
    }
}
#[test]
fn second_target_can_earn_discount_and_first_can_raise_price() {
    let pair = BELL.replace(
        "ValidTgts$ Creature",
        "ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
    );
    for n in [0, 2] {
        let (mut sc, _, own, other) = scene(&pair, n);
        sc.card(A, Battlefield, "Test Plum Archive");
        let own2 = sc.card(A, Battlefield, "Test Plum Fox");
        let other2 = sc.card(B, Battlefield, "Test Plum Fox");
        sc.card(B, Battlefield, "Test Plum Shield");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        assert_eq!(offered(&s, other), n == 2);
        s.target_object(if n == 2 { other } else { own2 });
        assert!(!offered(&s, other2));
        s.target_object(own).pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert!(s.st.object(own).tapped);
    }
}
#[test]
fn equip_earns_but_a_spell_never_uses_the_cut_or_draw() {
    let (mut sc, bell, own, _) = scene(BELL, 0);
    sc.card(A, Battlefield, "Test Plum Archive");
    let tool = sc.card(A, Battlefield, "Test Plum Tool");
    sc.card(A, Hand, "Test Plum Peace");
    let mut s = Script::new(sc.build());
    s.cast("Test Plum Peace")
        .target_object(own)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(can(&s, bell));
    s.activate("Test Plum Tool")
        .target_object(own)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.object(tool).attached_to, Some(own));
    assert!(!can(&s, bell));
}
#[test]
fn activated_by_an_opponent_triggers_once_without_spending_the_discount() {
    let (mut sc, bell, own, _) = scene(BELL, 0);
    sc.card(A, Battlefield, "Test Plum Archive");
    sc.card(B, Battlefield, "Test Plum Drum");
    let mut s = Script::new(sc.build());
    s.pass()
        .activate("Test Plum Drum")
        .target_object(own)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(can(&s, bell));
    s.activate(NAME).target_object(own).pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn no_color_reduction_and_not_on_another_turn() {
    for (n, active, ok) in [(0, A, false), (1, B, false), (1, A, true)] {
        let (mut sc, bell, own, _) = scene(&BELL.replace("Cost$ 3", "Cost$ 3 U"), n);
        sc.card(A, Battlefield, "Test Plum Archive");
        sc.turn(active, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        assert_eq!(can(&s, bell), ok);
        if ok {
            s.activate(NAME).target_object(own).pay();
            assert_eq!(s.st.stack.len(), 2);
        }
    }
}
#[test]
fn copy_with_new_targets_triggers_but_is_not_a_new_activation() {
    let (mut sc, bell, own, other) = scene(BELL, 1);
    sc.cards(
        A,
        Battlefield,
        &["Test Plum Archive", "Test Plum Glass", "Test Plum Drum"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Plum Drum")
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept)
        .pay()
        .target_object(own);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(can(&s, bell));
}
#[test]
fn reject_different_source_and_usage_tests() {
    for bad in [
        GUIDE.replace("You.Active", "You"),
        GUIDE.replace("LE1", "LE2"),
        GUIDE.replace("~inZoneBattlefield", "~inZoneGraveyard"),
        GUIDE.replace("ValidSource$ Activated", "ValidSource$ Spell"),
        GUIDE.replace("ActivationLimit$ 1", "ActivationLimit$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn optional_target_cannot_be_skipped_if_needed_to_pay() {
    let optional = BELL.replace(
        "ValidTgts$ Creature",
        "ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1",
    );
    for n in [0, 3] {
        let (mut sc, _, own, other) = scene(&optional, n);
        sc.card(A, Battlefield, "Test Plum Archive");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickN {
                min: usize::from(n == 0),
                max: 1
            }
        );
        assert_eq!(offered(&s, other), n == 3);
        if n == 0 {
            s.target_object(own);
        } else {
            s.respond(engine_core::Response::Pick(Vec::new()));
        }
        s.pay();
        assert_eq!(s.st.player(A).activated_targeting_creature, n == 0);
    }
}
#[test]
fn no_legal_own_target_prevents_free_activation() {
    let (mut sc, bell, own, _) = scene(BELL, 0);
    sc.card(A, Battlefield, "Test Plum Archive");
    let mut st = sc.build();
    st.objects.get_mut(&own).unwrap().controller = B;
    let s = Script::new(st);
    assert!(!can(&s, bell));
}
#[test]
fn paying_with_the_target_itself_keeps_the_discount_and_trigger() {
    let bell = BELL
        .replace("Types:Artifact", "Types:Creature Plant\nPT:2/2")
        .replace("Cost$ 3", "Cost$ 3 Sac<1/CARDNAME>");
    let (mut sc, source, _, _) = scene(&bell, 0);
    sc.card(A, Battlefield, "Test Plum Archive");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(source).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(s.st.player(A).activated_targeting_creature);
}
#[test]
fn announcing_x_can_require_your_creature() {
    let bell = BELL
        .replace("Tap | Cost$ 3", "DealDamage | NumDmg$ X | Cost$ X")
        .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
    let (mut sc, _, own, other) = scene(&bell, 1);
    sc.card(A, Battlefield, "Test Plum Archive");
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickNumber { min: 0, max: 4 }
    );
    s.x(4);
    assert!(offered(&s, own));
    assert!(!offered(&s, other));
    s.target_object(own).pay().pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Plum Fox").is_some());
}
