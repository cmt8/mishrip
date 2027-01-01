//! D-1270. Choosing blocks does not transfer control of the blockers or their mana.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, events::Event,
    layers::controller_of, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LEADER: &str = "Name:Test Chorus General\nManaCost:2 W\nTypes:Creature Soldier\nPT:3/3\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | IsPresent$ Creature.attacking+Other | PresentCompare$ GE3 | NoResolvingCheck$ True | Execute$ Order | TriggerDescription$ Text.\n\
SVar:Order:DB$ Effect | StaticAbilities$ Choose | Duration$ UntilEndOfCombat\n\
SVar:Choose:Mode$ Continuous | Affected$ Player | DeclaresBlockers$ You | Description$ Text.\nOracle:Text.";
const CALL: &str = "Name:Test Horn of Battle\nManaCost:3\nTypes:Artifact\n\
A:AB$ Effect | Cost$ 0 | StaticAbilities$ Insist,Choose | SpellDescription$ Text.\n\
SVar:Insist:Mode$ MustBlock | ValidCreature$ Creature.OppCtrl | Description$ Text.\n\
SVar:Choose:Mode$ Continuous | Affected$ Player.Opponent | DeclaresBlockers$ You | Description$ Text.\nOracle:Text.";
const PLAN: &str = "Name:Test Frenzied Field\nManaCost:2 R\nTypes:Enchantment\n\
S:Mode$ MustBlock | ValidCreature$ Creature | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Player | DeclaresBlockers$ AttackingPlayer | Description$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Toll Raider\nManaCost:3\nTypes:Creature Human\nPT:2/3\n\
S:Mode$ CantBlockUnless | IsPresent$ Card.Self+attacking | ValidCard$ Creature | Cost$ 1 | Description$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Field Elf\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:Text.";
const FLY: &str =
    "Name:Test Field Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Text.";
const KILL: &str = "Name:Test Field Removal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LEADER, CALL, PLAN, TOLL, ELF, FLY, KILL], &[]),
        1270,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
fn block(s: &mut Script, blocker: ObjectId, attacker: ObjectId) {
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { blocker, attacker }
    });
}

#[test]
fn the_attack_threshold_is_checked_once_even_if_the_source_leaves() {
    for n in [3, 4] {
        let mut sc = scenario();
        let general = sc.card(A, Battlefield, "Test Chorus General");
        let others = sc.cards(A, Battlefield, &vec!["Test Field Elf"; n - 1]);
        let b = sc.card(B, Battlefield, "Test Field Elf");
        let c = sc.card(C, Battlefield, "Test Field Elf");
        sc.card(A, Hand, "Test Field Removal");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, general, B);
        for (i, &a) in others.iter().enumerate() {
            attack(&mut s, a, if i == 0 { B } else { C });
        }
        assert_eq!(s.st.stack.len(), usize::from(n == 4));
        if n == 4 {
            s.cast("Test Field Removal")
                .target_object(general)
                .pass_all()
                .pass_all();
            assert!(!s.st.still_there(general));
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(s.who(), if n == 4 { A } else { B });
        assert!(s.options().contains(&OptionDesc::Block {
            blocker: b,
            attacker: others[0]
        }));
        assert!(!s.options().contains(&OptionDesc::Block {
            blocker: b,
            attacker: others[1]
        }));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.who(), if n == 4 { A } else { C });
        block(&mut s, c, others[1]);
        assert_eq!(controller_of(&s.st, c), C);
        assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 1);
    }
}

#[test]
fn the_active_player_chooses_but_cannot_ignore_evasion_or_mandatory_blocks() {
    let mut sc = scenario();
    sc.card(C, Battlefield, "Test Frenzied Field");
    let bird = sc.card(A, Battlefield, "Test Field Bird");
    let elf = sc.card(A, Battlefield, "Test Field Elf");
    let blocker = sc.card(B, Battlefield, "Test Field Elf");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, bird, B);
    attack(&mut s, elf, B);
    s.pass_all();
    assert_eq!(s.who(), A);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    assert_eq!(
        s.options(),
        &[OptionDesc::Block {
            blocker,
            attacker: elf
        }]
    );
    block(&mut s, blocker, elf);
}

#[test]
fn a_later_effect_can_give_another_player_the_choice() {
    let mut sc = scenario();
    sc.card(C, Battlefield, "Test Horn of Battle");
    sc.card(B, Battlefield, "Test Frenzied Field");
    let a = sc.card(A, Battlefield, "Test Field Elf");
    let b = sc.card(B, Battlefield, "Test Field Elf");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, a, B);
    s.pass()
        .pass()
        .activate("Test Horn of Battle")
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), C);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 1, max: 1 }
    ));
    block(&mut s, b, a);
    assert_eq!(controller_of(&s.st, b), B);
}

#[test]
fn defender_can_decline_and_repropose_without_spending_or_committing_any_block() {
    for funded in [false, true] {
        let mut sc = scenario();
        sc.card(A, Battlefield, "Test Frenzied Field");
        let attacker = sc.card(A, Battlefield, "Test Toll Raider");
        let blocker = sc.card(B, Battlefield, "Test Field Elf");
        if funded {
            sc.card(B, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, attacker, B);
        s.pass_all();
        assert_eq!(s.who(), A);
        assert!(matches!(
            s.decision().prim,
            Primitive::PickN { min: 0, max: 1 }
        ));
        block(&mut s, blocker, attacker);
        assert_eq!(s.who(), B);
        assert_eq!(s.kind(), ChoiceKind::AcceptBlockCost { generic: 1 });
        assert_eq!(player_view(&s.st, B).proposed_blocks, [(blocker, attacker)]);
        assert!(player_view(&s.st, A).proposed_blocks.is_empty());
        assert_eq!(s.options().contains(&OptionDesc::Accept), funded);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
        assert_eq!(s.who(), A);
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        s.respond(Response::Pick(vec![]));
        assert_eq!(
            s.count(|e| matches!(e, Event::BlockCost { .. } | Event::BlockerDeclared { .. })),
            0
        );
        if funded {
            copy.pick("accept", |_, o| *o == OptionDesc::Accept);
            assert_eq!(copy.kind(), ChoiceKind::PayMana);
            assert_eq!(copy.who(), B);
            copy.pay();
            assert_eq!(
                copy.count(|e| matches!(
                    e,
                    Event::ManaPaid {
                        player: B,
                        amount: 1,
                        ..
                    }
                )),
                1
            );
            assert_eq!(
                copy.st.combat.as_ref().unwrap().attackers[0].blockers,
                [blocker]
            );
        }
    }
}

#[test]
fn unsupported_assignments_and_attack_declarations_do_not_compile() {
    for script in [
        LEADER.replace("DeclaresBlockers$ You", "DeclaresBlockers$ Opponent"),
        LEADER.replace("Affected$ Player", "Affected$ You"),
        LEADER.replace(
            "DeclaresBlockers$ You",
            "DeclaresBlockers$ You | DeclaresAttackers$ You",
        ),
        PLAN.replace("AttackingPlayer", "You"),
        CALL.replace("Player.Opponent", "You"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
