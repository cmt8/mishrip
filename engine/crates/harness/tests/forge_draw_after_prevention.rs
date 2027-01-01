//! D-1658. A granted prevention ability with paired draws.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RING: &str = "Name:Test Reading Ring\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Animate | Cost$ T | ValidTgts$ Creature | Replacements$ Quiet | SpellDescription$ Text.\n\
 SVar:Quiet:Event$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Prevent$ True | IsCombat$ True | ReplaceWith$ Study | Description$ Text.\n\
 SVar:Study:DB$ Draw | Defined$ CardController & ReplacedTarget | NumCards$ Half\n\
 SVar:Half:ReplaceCount$DamageAmount/HalfDown\nOracle:Text.";
const CAT: &str = "Name:Test Library Cat\nManaCost:4\nTypes:Creature Cat\nPT:5/6\n\
 A:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Hard Rain\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const DIVIDE: &str = "Name:Test Shared Pile\nManaCost:4\nTypes:Enchantment\n\
 R:Event$ DrawCards | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | Number$ GE2 | ReplaceWith$ Split | Description$ Text.\n\
 SVar:Split:DB$ Draw | Defined$ You & ReplacedPlayer\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RING, CAT, LAW, DIVIDE], &[]),
        1658,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(C, Battlefield, "Test Reading Ring");
    sc
}

fn grant(s: &mut Script, cat: ObjectId) {
    s.pass()
        .pass()
        .activate("Test Reading Ring")
        .target_object(cat)
        .pay()
        .pass_all();
}

fn combat(s: &mut Script, cat: ObjectId) {
    for _ in 0..64 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack B", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: cat,
                    defender: B,
                }
            }),
            ChoiceKind::DeclareBlockers => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("combat did not finish");
}

fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn both_players_draw_rounded_down_even_when_the_damage_cannot_be_prevented() {
    for prevent in [true, false] {
        let mut sc = scene();
        let cat = sc.card(A, Battlefield, "Test Library Cat");
        if !prevent {
            sc.card(B, Battlefield, "Test Hard Rain");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(C, Battlefield, "Test Reading Ring").unwrap()))
            .join(" ");
        assert!(
            words.contains("combat damage")
                && words.contains("draw half that many cards, rounded down"),
            "{words}"
        );
        grant(&mut s, cat);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            combat(g, cat);
            assert_eq!(g.st.player(B).life, if prevent { 40 } else { 35 });
            assert_eq!(
                g.count(|e| matches!(e, Event::DamagePrevented { amount: 5, .. })),
                usize::from(prevent)
            );
            assert_eq!(draws(g), [A, A, B, B]);
        }
        assert_eq!(copy.st.state_hash(), s.st.state_hash());
    }
}

#[test]
fn a_draw_replacement_sees_the_whole_instruction_for_each_player() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, "Test Library Cat");
    sc.card(C, Battlefield, "Test Shared Pile");
    let mut s = Script::new(sc.build());
    grant(&mut s, cat);
    combat(&mut s, cat);
    assert_eq!(draws(&s), [A, C, B, C]);
}

#[test]
fn noncombat_damage_and_damage_to_a_blocker_are_unaffected() {
    for blocked in [true, false] {
        let mut sc = scene();
        let cat = sc.card(A, Battlefield, "Test Library Cat");
        let blocker = sc.card(B, Battlefield, "Test Library Cat");
        let mut s = Script::new(sc.build());
        grant(&mut s, cat);
        if blocked {
            combat(&mut s, cat);
            assert_eq!(s.st.object(blocker).damage_marked, 5);
        } else {
            s.activate("Test Library Cat")
                .target_player(B)
                .pay()
                .pass_all();
            assert_eq!(s.st.player(B).life, 37);
        }
        assert!(draws(&s).is_empty());
    }
}

#[test]
fn unsupported_draw_or_prevention_conditions_block() {
    for variant in [
        RING.replace("HalfDown", "HalfUp"),
        RING.replace("CardController & ReplacedTarget", "You & ReplacedTarget"),
        RING.replace("IsCombat$ True", "IsCombat$ False"),
        RING.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        RING.replace("NumCards$ Half", "NumCards$ Half | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&variant).is_empty(), "{variant}");
    }
}
