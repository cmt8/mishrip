//! D-2612. One attack requirement shared by all opposing life leaders.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, declaration::Duty,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const HUNTER: &str = "Name:Test Hunter\nManaCost:5\nTypes:Creature Giant\nPT:3/3\n\
 S:Mode$ MustAttack | ValidCreature$ Card.Self | MustAttack$ Opponent.lifeEQPeak | IsPresent$ Creature.YouCtrl+namedTest Herald; Sky Singer | PresentCompare$ EQ0 | Description$ Text.\n\
 SVar:Peak:Count$OppGreatestLifeTotal\nOracle:This attacks an opponent unless you control a certain creature.";
const HERALD: &str =
    "Name:Test Herald, Sky Singer\nManaCost:0\nTypes:Creature Human\nPT:1/1\nK:Flash\nOracle:Flash";
const WALKER: &str = "Name:Test Signpost\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAUNT: &str = "Name:Test Horn\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.OppCtrl | Goad$ True | Description$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Wall\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You\nOracle:Creatures can't attack you.";
const TAX: &str = "Name:Test Toll\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HEAL: &str = "Name:Test Heal\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
fn setup(b: i32, c: i32) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[HUNTER, HERALD, WALKER, TAUNT, BLOCK, TAX, KILL, HEAL],
            &[],
        ),
        2612,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for (p, n) in [(A, 80), (B, b), (C, c), (D, 19)] {
        sc.library(p, "Forest", 6);
        sc.life(p, n);
    }
    let id = sc.card(A, Battlefield, "Test Hunter");
    (sc, id)
}
fn prompt(s: &mut Script, min: usize) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(s.decision().prim, Primitive::PickN { min, max: 1 });
}
fn attack(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}
#[test]
fn tied_opponents_meet_one_requirement_and_their_planeswalkers_do_not() {
    let (mut sc, id) = setup(31, 31);
    let walker = sc.card(B, Battlefield, "Test Signpost");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.card(B, Battlefield, "Test Herald, Sky Singer");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("among your opponents")
            && text.contains("unless")
            && text.contains("test herald, sky singer"),
        "{text}"
    );
    prompt(&mut s, 1);
    assert_eq!(s.options(), [attack(id, B), attack(id, C)]);
    let rules = player_view(&s.st, A).declaration_rules.unwrap();
    let creature = &rules.rules.creatures[0];
    assert_eq!(
        creature.duties,
        [Duty::AttacksHighestLifeOpponentIfAble { source: id }]
    );
    for c in &creature.choices {
        assert_eq!(
            c.obeys,
            u32::from(c.option == attack(id, B) || c.option == attack(id, C))
        );
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("attack second leader", |_, o| *o == attack(id, C));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn late_change_in_life_or_control_of_the_named_creature_matters() {
    let (mut sc, id) = setup(30, 27);
    sc.card(C, Hand, "Test Heal");
    let mut s = Script::new(sc.build());
    s.pass().pass().cast("Test Heal").pass_all();
    prompt(&mut s, 1);
    assert_eq!(s.options(), [attack(id, C)]);
    for removed in [true, false] {
        let (mut sc, id) = setup(30, 27);
        let herald = sc.card(A, Battlefield, "Test Herald, Sky Singer");
        sc.tapped(herald);
        sc.card(B, Hand, "Test Dismiss");
        let mut s = Script::new(sc.build());
        if removed {
            s.pass()
                .cast("Test Dismiss")
                .target_object(herald)
                .pass_all();
        }
        prompt(&mut s, usize::from(removed));
        if removed {
            assert_eq!(s.options(), [attack(id, B)]);
        } else {
            assert_eq!(s.options(), [attack(id, B), attack(id, C), attack(id, D)]);
            s.respond(Response::Pick(vec![]));
        }
    }
}
#[test]
fn goad_prioritizes_the_other_tied_leader_but_can_compete_with_a_unique_leader() {
    for tied in [true, false] {
        let (mut sc, id) = setup(30, if tied { 30 } else { 25 });
        sc.card(B, Battlefield, "Test Horn");
        let mut s = Script::new(sc.build());
        prompt(&mut s, 1);
        if tied {
            assert_eq!(s.options(), [attack(id, C)]);
        } else {
            assert_eq!(s.options(), [attack(id, B), attack(id, C), attack(id, D)]);
        }
    }
}
#[test]
fn restrictions_and_attack_costs_do_not_promote_a_lower_ranked_opponent() {
    for barrier in ["Test Wall", "Test Toll"] {
        let (mut sc, id) = setup(30, 27);
        sc.card(B, Battlefield, barrier);
        sc.card(A, Battlefield, "Plains");
        let mut s = Script::new(sc.build());
        prompt(&mut s, 0);
        assert!(s.options().contains(&attack(id, C)));
        assert_eq!(s.options().contains(&attack(id, B)), barrier == "Test Toll");
        s.respond(Response::Pick(vec![]));
    }
    let (mut sc, id) = setup(30, 30);
    sc.card(B, Battlefield, "Test Wall");
    let mut s = Script::new(sc.build());
    prompt(&mut s, 1);
    assert_eq!(s.options(), [attack(id, C)]);
}
#[test]
fn reject_other_comparisons_sources_and_unbound_amounts() {
    for bad in [
        HUNTER.replace("Opponent.lifeEQPeak", "Opponent.lifeGEPeak"),
        HUNTER.replace("Opponent.lifeEQPeak", "Opponent.lifeEQOther"),
        HUNTER.replace("Count$OppGreatestLifeTotal", "Count$GreatestLifeTotal"),
        HUNTER.replace("Card.Self", "Creature.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
