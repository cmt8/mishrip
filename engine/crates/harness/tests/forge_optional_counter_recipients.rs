//! D-2186. See docs/rules-notes/d2186-optional-counter-recipients.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Fox Muster\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Order | TriggerZones$ Battlefield | TriggerDescription$ At the beginning of combat on your turn, ABILITY\n\
 SVar:Order:DB$ Charm | Choices$ Make,Grow | MinCharmNum$ 1 | CharmNum$ Count$Compare Count GE1.2.1 | AdditionalDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenOwner$ You | TokenScript$ test_tiny_fox | SpellDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | ChoiceAmount$ 2 | MinChoiceAmount$ 0 | Choices$ Fox.YouCtrl | ChoiceTitle$ Select foxes | SpellDescription$ Text.\n\
 SVar:Count:Count$Valid Card.IsCommander+YouCtrl\nOracle:Text.";
const FOX: &str =
    "Name:Test Silent Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nK:Shroud\nOracle:Shroud";
const TOKEN: &str = "Name:Test Tiny Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CAPTAIN: &str =
    "Name:Test Wolf Chief\nManaCost:1\nTypes:Legendary Creature Wolf\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Wolf Song\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(take: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALL, FOX, CAPTAIN, TAKE], &[("test_tiny_fox", TOKEN)]),
        2186,
    );
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Fox Muster");
    let leader = sc.commander(B, Battlefield, "Test Wolf Chief");
    let fox = sc.card(A, Battlefield, "Test Silent Fox");
    sc.card(B, Battlefield, "Test Silent Fox");
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Test Wolf Song");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("up to two")
            && text.contains("you may choose both")
            && !text.contains("as you cast"),
        "{text}"
    );
    if take {
        s.cast("Test Wolf Song").target_object(leader).pass_all();
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(
        s.decision().prim,
        Primitive::PickN {
            min: 1,
            max: if take { 2 } else { 1 }
        }
    );
    (s, fox, leader)
}
#[test]
fn cr_603_3c_modes_lock_before_a_control_change_but_recipients_do_not() {
    let (mut s, fox, leader) = scene(true);
    s.respond(Response::Pick(vec![0, 1]))
        .pass()
        .cast("Test Wolf Song")
        .target_object(leader)
        .pass_all()
        .pass_all();
    let token = s.find(A, Battlefield, "Test Tiny Fox").unwrap();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 2);
    for card in [fox, token] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        for card in [fox, token] {
            assert_eq!(g.st.object(card).counters_of(CounterKind::PlusOne), 1);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_115_1_untargeted_optional_choice_can_include_a_shrouded_creature() {
    for choose in [false, true] {
        let (mut s, fox, _) = scene(false);
        s.respond(Response::Pick(vec![1])).pass_all();
        assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
        s.respond(Response::Pick(if choose { vec![0] } else { vec![] }));
        assert_eq!(
            s.st.object(fox).counters_of(CounterKind::PlusOne),
            u32::from(choose)
        );
    }
}
#[test]
fn unsupported_choice_ranges_remain_blocked() {
    let spell = "Name:Test Fox Rally\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | ChoiceAmount$ 2 | MinChoiceAmount$ 0 | Choices$ Fox.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
    assert!(forge_test_blockers(spell).is_empty());
    for card in [
        spell.replace("MinChoiceAmount$ 0", "MinChoiceAmount$ 1"),
        spell.replace("ChoiceAmount$ 2", "ChoiceAmount$ 0"),
        spell.replace("ChoiceAmount$ 2", "ChoiceAmount$ 2 | ChoiceOptional$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
