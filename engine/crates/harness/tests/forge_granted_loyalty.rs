//! D-991. See docs/rules-notes/d991-granted-loyalty.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STONE: &str = "Name:Test Wind Stone\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Planeswalker.YouCtrl | AddAbility$ Raise & Reward | Description$ Text.\n\
 SVar:Raise:AB$ Proliferate | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | SpellDescription$ Text.\n\
 SVar:Reward:AB$ AddTurn | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Wind Ring\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Planeswalker\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Planeswalker | AddAbility$ Mend | Description$ Text.\n\
 SVar:Mend:AB$ GainLife | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Wind Guide\nManaCost:0\nTypes:Planeswalker Toy\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Wind Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STONE, AURA, WALKER, BREAK], &[]),
        991,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn walker(sc: &mut Scenario, p: PlayerId, n: u32) -> ObjectId {
    let id = sc.card(p, Battlefield, "Test Wind Guide");
    sc.counters(id, C::LOYALTY, n);
    id
}
fn available(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
        .count()
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("granted loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability}if *source==id&&ability.granted&&ability.index==index));
}
#[test]
fn each_walker_shares_a_limit_between_its_printed_and_granted_abilities() {
    let mut sc = scene(A);
    let stone = sc.card(A, Battlefield, "Test Wind Stone");
    let left = walker(&mut sc, A, 3);
    let right = walker(&mut sc, A, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(stone)).join(" ");
    assert!(
        text.contains("[0]") && text.contains("Proliferate"),
        "{text}"
    );
    assert_eq!(available(&s, stone), 0);
    assert_eq!(available(&s, left), 3);
    assert_eq!(available(&s, right), 2);
    activate(&mut s, left, 0);
    assert_eq!(available(&s, right), 0);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.pick("second walker", |_, o| {
        *o == OptionDesc::Card { card: right }
    });
    assert_eq!(s.st.object(right).counters_of(C::LOYALTY), 3);
    assert_eq!(available(&s, left), 0);
    assert_eq!(available(&s, right), 3);
    s.pick("printed",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability}if *source==right&&!ability.granted)).pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(available(&s, right), 0);
}
#[test]
fn paying_the_last_loyalty_and_losing_the_grant_does_not_stop_the_extra_turn() {
    let mut sc = scene(A);
    let stone = sc.card(A, Battlefield, "Test Wind Stone");
    let wiz = walker(&mut sc, A, 3);
    sc.card(A, Hand, "Test Wind Break");
    let mut s = Script::new(sc.build());
    activate(&mut s, wiz, 1);
    assert!(s.find(A, Graveyard, "Test Wind Guide").is_some());
    assert_eq!(s.st.object(stone).counters_of(C::LOYALTY), 0);
    s.cast("Test Wind Break").target_object(stone).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.turn.extra_turns.len(), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_granted_plus_ability_belongs_to_the_enchanted_permanent() {
    let mut sc = scene(B);
    let aura = sc.card(A, Battlefield, "Test Wind Ring");
    let wiz = walker(&mut sc, B, 3);
    let other = walker(&mut sc, B, 4);
    sc.attach(aura, wiz);
    let mut s = Script::new(sc.build());
    assert_eq!(available(&s, other), 1);
    assert_eq!(available(&s, wiz), 2);
    activate(&mut s, wiz, 0);
    assert_eq!(s.st.object(wiz).counters_of(C::LOYALTY), 5);
    assert_eq!(s.st.object(aura).counters_of(C::LOYALTY), 0);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 44);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn malformed_symbols_and_wrong_zones_stay_blocked() {
    for bad in [
        STONE.replace("0/LOYALTY", "1/CHARGE"),
        STONE.replace("SubCounter<3/LOYALTY>", "T SubCounter<3/LOYALTY>"),
        AURA.replace(
            "Mend:AB$ GainLife",
            "Mend:AB$ GainLife | ActivationZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
