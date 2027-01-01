//! D-1080. Prevented damage produces a targeted reflexive ability.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GLASS: &str = "Name:Test Glass Guard\nManaCost:0\nTypes:Creature Wall\nPT:0/5\nK:Lifelink\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | ReplaceWith$ Echo | PreventionEffect$ True | Description$ Text.\n\
SVar:Echo:DB$ ImmediateTrigger | Execute$ Return | RememberSVarAmount$ N | TriggerDescription$ Text.\n\
SVar:Return:DB$ DealDamage | ValidTgts$ Creature.Other,Player,Planeswalker.Other,Battle.Other | NumDmg$ M\n\
SVar:N:ReplaceCount$DamageAmount\nSVar:M:Count$TriggerRememberAmount\nOracle:Text.";
const LAW: &str = "Name:Test Cold Rule\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Cold Stone\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Cold Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Cold Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Cold Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GLASS, LAW, HIT, BREAK, STOP, CUB], &[]),
        1080,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Glass Guard");
    sc.cards(
        A,
        Hand,
        &["Test Cold Stone", "Test Cold Snap", "Test Cold Silence"],
    );
    sc.card(B, Battlefield, "Test Cold Cub");
    sc
}
#[test]
fn the_target_is_chosen_later_and_the_damage_uses_the_last_source() {
    let mut s = Script::new(board().build());
    let id = s.find(A, Battlefield, "Test Glass Guard").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("When damage is prevented this way") && text.contains("any other target"),
        "{text}"
    );
    s.cast("Test Cold Stone").target_object(id).pass_all();
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert!(s.find(A, Graveyard, "Test Cold Stone").is_some());
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if *t==id))
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_player(B)
        .cast("Test Cold Snap")
        .target_object(id)
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Glass Guard").is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (23, 17));
}
#[test]
fn the_trigger_can_be_countered_or_lose_its_target() {
    for counter in [true, false] {
        let mut s = Script::new(board().build());
        let victim = s.find(B, Battlefield, "Test Cold Cub").unwrap();
        s.cast("Test Cold Stone")
            .target("Test Glass Guard")
            .pass_all()
            .target_object(victim);
        if counter {
            let trigger = s.st.stack.last().unwrap().id;
            s.cast("Test Cold Silence").target_object(trigger);
        } else {
            s.cast("Test Cold Snap").target_object(victim);
        }
        s.pass_all().pass_all();
        assert_eq!(s.find(B, Battlefield, "Test Cold Cub").is_some(), counter);
        assert_eq!(s.st.player(A).life, 20);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn damage_that_cant_be_prevented_makes_no_trigger() {
    let mut sc = board();
    sc.card(B, Battlefield, "Test Cold Rule");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Glass Guard").unwrap();
    s.cast("Test Cold Stone").target_object(id).pass_all();
    assert_eq!(s.st.object(id).damage_marked, 3);
    assert!(s.st.stack.is_empty());
}
#[test]
fn simultaneous_blockers_produce_one_trigger_for_the_total() {
    let mut sc = board();
    sc.card(B, Battlefield, "Test Cold Cub");
    let mut s = Script::new(sc.build());
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            ChoiceKind::ChooseTargets { .. } => {
                assert_eq!(s.st.stack.len(), 1);
                s.target_player(B).pass_all();
                assert_eq!((s.st.player(A).life, s.st.player(B).life), (24, 16));
                return;
            }
            kind => panic!("{kind:?}"),
        };
    }
    panic!("no prevention trigger")
}
#[test]
fn reject_mismatched_amounts_recipients_and_replacement_modes() {
    for bad in [
        GLASS.replace("Count$TriggerRememberAmount", "Count$xPaid"),
        GLASS.replace(
            "ReplaceCount$DamageAmount",
            "ReplaceCount$DamageAmount/HalfUp",
        ),
        GLASS.replace("Card.Self", "Creature.YouCtrl"),
        GLASS.replace(
            "PreventionEffect$ True",
            "PreventionEffect$ True | AlwaysReplace$ True",
        ),
        GLASS.replace(
            "PreventionEffect$ True",
            "PreventionEffect$ True | ExecuteMode$ PerSource",
        ),
        GLASS.replace("Battle.Other", "Battle"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
