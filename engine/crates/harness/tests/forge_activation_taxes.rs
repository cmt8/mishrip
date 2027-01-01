//! D-885. See docs/rules-notes/d885-activation-taxes.md.
use card_model::{Color, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crystal Bell";
const BELL: &str = "Name:Test Crystal Bell\nManaCost:0\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Fox Guardian\nManaCost:U\nTypes:Creature Fox\nPT:1/3\n\
S:Mode$ RaiseCost | ValidTarget$ Fox.YouCtrl+inZoneBattlefield | Activator$ Player.Opponent | Type$ Ability | Amount$ 2 | Description$ Text.\nOracle:Protect a target you control.";
const PAIR: &str = "Name:Test Crystal Bell\nManaCost:0\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Swift Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CUT: &str = "Name:Test Forgemaster\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | MinMana$ 1 | Description$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Forge\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | Description$ Text.\nOracle:Text.";
const BOW: &str = "Name:Test Crystal Bell\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ X T | ValidTgts$ Creature | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const PAINT: &str = "Name:Test Crystal Bell\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:Tint\nSVar:Tint:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
A:AB$ Tap | Cost$ 1 T | ValidTgts$ Creature | ManaRestriction$ ChosenColor | SpellDescription$ Text.\nOracle:Spend only mana of the chosen color to activate this ability.";
const SPELL: &str = "Name:Test Cold Snap\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TRIGGER: &str = "Name:Test Frozen Pool\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Chill | TriggerDescription$ Text.\n\
SVar:Chill:DB$ Tap | ValidTgts$ Creature\nOracle:Text.";
fn scene(bell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[bell, SHIELD, FOX, CUT, FREE, SPELL, TRIGGER], &[]),
        885,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
}

#[test]
fn a_tap_only_activation_can_need_mana_and_still_share_one_increase() {
    for lands in 0..=2 {
        let mut sc = scene(PAIR, lands);
        let bell = sc.card(A, Battlefield, NAME);
        let shield = sc.card(B, Battlefield, "Test Fox Guardian");
        let fox = sc.card(B, Battlefield, "Test Swift Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(shield)).join(" ");
        assert!(text.contains("Abilities your opponents activate that target a Fox you control cost {2} more to activate."),"{text}");
        assert_eq!(can(&s, bell), lands == 2);
        if lands == 2 {
            s.activate(NAME).target_object(fox).target_object(shield);
            assert!(!s.st.object(bell).tapped);
            let mut r = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut r] {
                g.pay().pass_all();
                for id in [bell, shield, fox] {
                    assert!(g.st.object(id).tapped);
                }
            }
            assert_eq!(s.st.state_hash(), r.st.state_hash());
        }
    }
}
#[test]
fn distinct_sources_stack_and_friendly_objects_remain_available() {
    for lands in [2, 3, 4] {
        let mut sc = scene(BELL, lands);
        sc.card(A, Battlefield, NAME);
        let own = sc.card(A, Battlefield, "Test Swift Fox");
        let one = sc.card(B, Battlefield, "Test Fox Guardian");
        let two = sc.card(B, Battlefield, "Test Fox Guardian");
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        assert!(offered(&s, own));
        for id in [one, two] {
            assert_eq!(offered(&s, id), lands == 4);
        }
        s.target_object(own).pass_all();
        assert!(s.st.object(own).tapped);
    }
}
#[test]
fn include_the_increase_before_an_activation_reduction_with_a_floor() {
    for (name, lands, legal) in [
        ("Test Forge", 0, true),
        ("Test Forgemaster", 0, false),
        ("Test Forgemaster", 1, true),
    ] {
        let mut sc = scene(BELL, lands);
        let bell = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, name);
        let shield = sc.card(B, Battlefield, "Test Fox Guardian");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, bell), legal);
        if legal {
            s.activate(NAME).target_object(shield).pay().pass_all();
            assert!(s.st.object(shield).tapped);
        }
    }
}
#[test]
fn x_cannot_consume_mana_reserved_for_a_required_target() {
    let mut sc = scene(BOW, 4);
    sc.card(A, Battlefield, NAME);
    let shield = sc.card(B, Battlefield, "Test Fox Guardian");
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.x(2).target_object(shield).pay().pass_all();
    assert_eq!(s.st.object(shield).damage_marked, 2);
}
#[test]
fn the_color_restriction_applies_to_the_entire_price() {
    for islands in [2, 3] {
        let mut sc = scene(PAINT, islands);
        sc.card(A, Hand, NAME);
        sc.card(A, Battlefield, "Forest");
        let other = sc.card(B, Battlefield, "Test Fox Guardian");
        let own = sc.card(A, Battlefield, "Test Swift Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pass_all()
            .pick("choose", |_, o| {
                *o == OptionDesc::Color { color: Color::Blue }
            })
            .activate(NAME);
        assert!(offered(&s, own));
        assert_eq!(offered(&s, other), islands == 3);
        let target = if islands == 3 { other } else { own };
        s.target_object(target).pay().pass_all();
        assert!(s.st.object(target).tapped);
    }
}
#[test]
fn spells_and_triggers_do_not_pay_for_activation() {
    for name in ["Test Cold Snap", "Test Frozen Pool"] {
        let mut sc = scene(BELL, 0);
        sc.card(A, Hand, name);
        let shield = sc.card(B, Battlefield, "Test Fox Guardian");
        let mut s = Script::new(sc.build());
        s.cast(name);
        if name == "Test Frozen Pool" {
            s.pass_all();
        }
        s.target_object(shield).pass_all();
        assert!(s.st.object(shield).tapped);
    }
}
#[test]
fn reject_unsupported_cost_types_and_extra_conditions() {
    for (old, new) in [
        ("Type$ Ability", "Type$ Triggered"),
        ("Amount$ 2", "Cost$ PayLife<1>"),
        ("Amount$ 2", "Amount$ 2 | ValidCard$ Artifact"),
        (
            "Type$ Ability",
            "Type$ Ability | ValidSpell$ Activated.ManaAbility",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SHIELD.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
