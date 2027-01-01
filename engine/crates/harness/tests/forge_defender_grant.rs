//! D-1757. See docs/rules-notes/d1757-defender-grant.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Forest Teacher";
const TEACH: &str = "Name:Test Forest Teacher\nManaCost:4 G\nTypes:Creature Treefolk\nPT:2/6\nK:Defender\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ X | Description$ Text.\n\
SVar:X:Count$Valid Creature.YouCtrl$CardToughness\n\
A:AB$ Pump | Cost$ U | ValidTgts$ Creature.YouCtrl | NumAtt$ +2 | SubAbility$ Key | SpellDescription$ Text.\n\
SVar:Key:DB$ Effect | StaticAbilities$ Permit | RememberObjects$ Targeted | ForgetOnMoved$ Battlefield | Triggers$ Read | SubAbility$ Lesson\n\
SVar:Permit:Mode$ CanAttackDefender | ValidCard$ Card.IsRemembered | Description$ Text.\n\
SVar:Lesson:DB$ Animate | Triggers$ Read | Defined$ Targeted\n\
SVar:Read:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Cards | TriggerDescription$ Text.\n\
SVar:Cards:DB$ Draw | Defined$ You | NumCards$ N\nSVar:N:Count$CardToughness\nOracle:Target creature you control gets +2/+0 until end of turn.";
const WALL: &str =
    "Name:Test Forest Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/3\nK:Defender\nOracle:Defender";
const READER: &str = "Name:Test Forest Reader\nManaCost:0\nTypes:Creature Wizard\nPT:*/*\n\
S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ P | SetToughness$ P | Description$ Text.\nSVar:P:Count$CardsInYourHand\nOracle:Text.";
const GROW: &str = "Name:Test Forest Bark\nManaCost:0\nTypes:Instant\nA:SP$ Pump | NumDef$ +2 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Forest Fog\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Forest Charm\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TEACH, WALL, READER, GROW, LEAVE, TAKE], &[]),
        1757,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn the_discount_measures_the_hand_after_announcement_and_leaves_colored_mana() {
    for (extra, green, can) in [(3, true, false), (4, true, true), (5, false, false)] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        sc.cards(A, Hand, &vec!["Forest"; extra]);
        sc.card(A, Battlefield, "Test Forest Reader");
        sc.card(B, Battlefield, "Test Forest Wall");
        sc.card(A, Battlefield, if green { "Forest" } else { "Island" });
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), can);
        if can {
            s.cast(NAME).pay().pass_all();
            let id = s.find(A, Battlefield, NAME).unwrap();
            assert_eq!(chars(&s.st, id).mana_value(), 5);
        }
    }
}
fn before_attack() -> (Script, ObjectId, ObjectId) {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    let source = sc.card(A, Battlefield, NAME);
    let wall = sc.card(A, Battlefield, "Test Forest Wall");
    sc.cards(A, Battlefield, &["Island"; 2]);
    sc.cards(A, Hand, &["Test Forest Bark", "Test Forest Fog"]);
    sc.card(B, Hand, "Test Forest Charm");
    (Script::new(sc.build()), source, wall)
}
fn attack(s: &mut Script, wall: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: wall,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
}
#[test]
fn a_single_granted_trigger_draws_for_the_actual_wall_even_if_it_leaves() {
    for left in [false, true] {
        let (mut s, source, wall) = before_attack();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("defender") && text.contains("its toughness"),
            "{text}"
        );
        s.activate(NAME).target_object(wall).pay().pass_all();
        assert_eq!(chars(&s.st, wall).power, Some(2));
        assert!(chars(&s.st, wall).has(Keyword::Defender));
        assert!(s.st.delayed.is_empty());
        attack(&mut s, wall);
        assert_eq!(s.st.player(B).life, 18);
        assert_eq!(s.st.stack.len(), 1);
        assert!(
            matches!(s.st.stack[0].kind,engine_core::stack::StackKind::Ability{source,triggered:true,..} if source==wall)
        );
        s.cast("Test Forest Bark").target_object(wall).pass_all();
        if left {
            s.cast("Test Forest Fog").target_object(wall).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.list(Library, A).len(), 11);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn two_activations_give_two_triggers() {
    let (mut s, _, wall) = before_attack();
    for _ in 0..2 {
        s.activate(NAME).target_object(wall).pay().pass_all();
    }
    attack(&mut s, wall);
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.zones.list(Library, A).len(), 10);
}
#[test]
fn stealing_the_target_prevents_both_effects() {
    let (mut s, _, wall) = before_attack();
    s.activate(NAME)
        .target_object(wall)
        .pay()
        .pass()
        .cast("Test Forest Charm")
        .target_object(wall)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(chars(&s.st, wall).power, Some(0));
    assert!(s.st.delayed.is_empty());
}
#[test]
fn changed_listeners_and_grants_do_not_use_the_duplicate_path() {
    for bad in [
        TEACH.replace("ValidSource$ Card.Self", "ValidSource$ Creature.YouCtrl"),
        TEACH.replace("Triggers$ Read | Defined", "Triggers$ Missing | Defined"),
        TEACH.replace("CombatDamage$ True", "CombatDamage$ False"),
        TEACH.replace("Defined$ Targeted", "Defined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
