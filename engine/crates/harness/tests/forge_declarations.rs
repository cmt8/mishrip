//! Declarations judged as a whole (D-094): requirements and restrictions on attacking and
//! blocking, and goad. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/508.1cd-509.1bc-701.15-requirements.md (CR 506.5, 508.1c–d, 509.1b–c,
//! 701.15, 702.111b).

use engine_core::client::{EventView, Seat};
use engine_core::declaration::{Answer, Duty, Refusal};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const TAUNT: &str = "Name:Test Taunt\nManaCost:R\nTypes:Sorcery\n\
    A:SP$ Goad | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Goad target creature.\n\
    Oracle:Goad target creature.";
const BERSERKER: &str = "Name:Test Berserker\nManaCost:1 R\nTypes:Creature Human Berserker\nPT:2/2\n\
    S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ CARDNAME attacks each combat if able.\n\
    Oracle:This creature attacks each combat if able.";
const COMPANION: &str = "Name:Test Companion\nManaCost:1 W\nTypes:Creature Hyena\nPT:3/2\n\
    K:CARDNAME can't attack alone.\nOracle:This creature can't attack alone.";
const SENTRY: &str = "Name:Test Eager Sentry\nManaCost:1 W\nTypes:Creature Soldier\nPT:1/3\n\
    S:Mode$ MustBlock | ValidCreature$ Card.Self | Description$ CARDNAME blocks each combat if able.\n\
    Oracle:This creature blocks each combat if able.";
const BRUTE: &str =
    "Name:Test Menace Brute\nManaCost:2 B\nTypes:Creature Ogre\nPT:3/3\nK:Menace\nOracle:Menace";
const LURE: &str = "Name:Test Lure Beast\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
    K:All creatures able to block CARDNAME do so.\nOracle:All creatures able to block this creature do so.";
const DECOY: &str = "Name:Test Decoy\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
    K:CARDNAME must be blocked if able.\nOracle:This creature must be blocked if able.";
const PROVOKER: &str = "Name:Test Provoker\nManaCost:2 G\nTypes:Creature Elf\nPT:2/2\n\
    A:AB$ MustBlock | Cost$ G | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Target creature blocks CARDNAME this turn if able.\n\
    Oracle:{G}: Target creature blocks this creature this turn if able.";
const PLAIN: &str = "Name:Test Plain Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";

fn scenario(players: usize, cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players as u8),
        forge_test_catalog(cards, &[]),
        43,
    );
    for p in 0..players {
        sc.library(PlayerId(p as u8), "Forest", 20);
    }
    sc
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never got there");
}

fn about(o: &OptionDesc) -> Option<ObjectId> {
    match o {
        OptionDesc::Attack { attacker, .. }
        | OptionDesc::AttackBattle { attacker, .. }
        | OptionDesc::AttackPlaneswalker { attacker, .. } => Some(*attacker),
        OptionDesc::Block { blocker, .. } => Some(*blocker),
        _ => None,
    }
}

/// To the declaration question about `creature`.
fn to_question(s: &mut Script, kind: ChoiceKind, creature: ObjectId) {
    drive_until(s, |s| {
        s.kind() == kind && s.options().first().and_then(about) == Some(creature)
    });
}

fn min(s: &Script) -> usize {
    match s.decision().prim {
        Primitive::PickN { min, .. } => min,
        _ => panic!("a pick"),
    }
}

fn defenders(s: &Script) -> Vec<PlayerId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Attack { defender, .. } => Some(*defender),
            _ => None,
        })
        .collect()
}

fn goaded(mut st: GameState, c: ObjectId, by: &[PlayerId]) -> GameState {
    st.objects.get_mut(&c).unwrap().goaded = by.to_vec();
    st
}

fn attack(s: &mut Script, defender: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o, OptionDesc::Attack { defender: d, .. } if *d == defender),
    );
}

fn no(s: &mut Script) {
    s.respond(Response::Pick(Vec::new()));
}

// CR 508.1d (2026-11-06): a creature that "attacks each combat if able" isn't offered "no";
// it may attack any opponent (each attack obeys its one requirement).
#[test]
fn cr_508_1d_attacks_each_combat_if_able() {
    let mut sc = scenario(4, &[BERSERKER]);
    let b = sc.card(P0, Zone::Battlefield, "Test Berserker");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, ChoiceKind::DeclareAttackers, b);
    assert_eq!(min(&s), 1, "no \"don't attack\"");
    assert_eq!(defenders(&s), [P1, P2, P3]);
    // Invariant 12: "no" is rejected before any mutation.
    let mut c = s.st.clone();
    let before = c.state_hash();
    assert!(engine_core::step(&mut c, Response::Pick(Vec::new())).is_err());
    assert_eq!(c.state_hash(), before);
    attack(&mut s, P2);
    assert!(
        s.count(|e| matches!(e, Event::AttackerDeclared { attacker, .. } if *attacker == b)) == 1
    );
}

// CR 701.15b (2026-11-06): goaded by P1, the creature attacks each combat if able and a
// player other than P1 if able: P2 or P3, not P1.
#[test]
fn cr_701_15b_goaded_attacks_another_player() {
    let mut sc = scenario(4, &[PLAIN]);
    let c = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), c, &[P1]));
    to_question(&mut s, ChoiceKind::DeclareAttackers, c);
    assert_eq!(min(&s), 1);
    assert_eq!(defenders(&s), [P2, P3]);
    // The client is told why: goaded by P1; each choice's count of requirements.
    let v = engine_core::player_view(&s.st, P0);
    let p = v.declaration_rules.expect("the rules");
    assert_eq!(p.rules.creatures[0].duties, [Duty::Goaded { by: P1 }]);
    let obeys: Vec<u32> = p.rules.creatures[0]
        .choices
        .iter()
        .map(|c| c.obeys)
        .collect();
    assert_eq!(obeys, [1, 2, 2], "P1 obeys 1 (attacks), P2 and P3 obey 2");
    assert_eq!(
        p.rules.judge(&[Some(0)]),
        Err(Refusal::Requirements {
            obeyed: 1,
            possible: 2
        })
    );
    assert_eq!(
        p.rules.judge(&[None]),
        Err(Refusal::Requirements {
            obeyed: 0,
            possible: 2
        })
    );
    // Every seat sees that it is goaded, and by whom.
    let theirs = engine_core::player_view(&s.st, P2);
    let o = theirs.battlefield.iter().find(|o| o.id == c).unwrap();
    assert_eq!(o.goaded, [P1]);
    assert!(
        theirs.declaration_rules.is_none(),
        "the rules are the decider's"
    );
}

// CR 701.15c: goaded by P1 and P2 — only P3 obeys all four requirements.
#[test]
fn cr_701_15c_goaded_by_two_players() {
    let mut sc = scenario(4, &[PLAIN]);
    let c = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), c, &[P1, P2]));
    to_question(&mut s, ChoiceKind::DeclareAttackers, c);
    assert_eq!(defenders(&s), [P3]);
}

// CR 701.15b in a two-player game: the goader is the only player it can attack — it must.
#[test]
fn cr_701_15b_two_players_attacks_the_goader() {
    let mut sc = scenario(2, &[PLAIN]);
    let c = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), c, &[P1]));
    to_question(&mut s, ChoiceKind::DeclareAttackers, c);
    assert_eq!((min(&s), defenders(&s)), (1, vec![P1]));
}

// CR 701.15a, 701.15d: goad by a spell — every seat is told; goading again by the same
// player does nothing; it ends as the goader's next turn begins.
#[test]
fn cr_701_15a_goad_and_its_end() {
    let mut sc = scenario(2, &[TAUNT, PLAIN]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.cards(P0, Zone::Hand, &["Test Taunt", "Test Taunt"]);
    let c = sc.card(P1, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    s.cast("Test Taunt");
    s.target_object(c).pay().pass_all();
    s.cast("Test Taunt");
    s.target_object(c).pay().pass_all();
    assert_eq!(s.st.object(c).goaded, [P0]);
    let theirs = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    let told = theirs
        .iter()
        .filter(|e| matches!(e, Event::Goaded { object, by } if *object == c && *by == P0))
        .count();
    assert_eq!(
        told, 1,
        "once (701.15d), and the goaded creature's controller is told"
    );
    // P1's turn: it attacks P0 (the only other player), then P0's turn ends the goad.
    to_question(&mut s, ChoiceKind::DeclareAttackers, c);
    assert_eq!(min(&s), 1);
    attack(&mut s, P0);
    drive_until(&mut s, |s| s.st.turn.active == P0);
    assert!(s.st.object(c).goaded.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::GoadEnded { object, by } if *object == c && *by == P0)),
        1
    );
}

// CR 508.1c and its example (2026-11-06): two creatures that "can't attack alone" may attack
// together; once the first attacks the second must too (alone, the first would break it).
#[test]
fn cr_508_1c_cant_attack_alone() {
    let mut sc = scenario(2, &[COMPANION]);
    let a = sc.card(P0, Zone::Battlefield, "Test Companion");
    let b = sc.card(P0, Zone::Battlefield, "Test Companion");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, ChoiceKind::DeclareAttackers, a);
    assert_eq!(min(&s), 0, "may stay home, or attack with the other");
    attack(&mut s, P1);
    to_question(&mut s, ChoiceKind::DeclareAttackers, b);
    assert_eq!(min(&s), 1, "the first can't attack alone");
    attack(&mut s, P1);
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
}

// CR 506.5, 508.1c: with no other creature that could attack with it, it isn't asked.
#[test]
fn cr_508_1c_alone_with_no_company_is_not_asked() {
    let mut sc = scenario(2, &[COMPANION]);
    sc.card(P0, Zone::Battlefield, "Test Companion");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers || s.st.turn.step == Step::EndOfCombat
    });
    assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
    assert!(s.st.combat.as_ref().is_none_or(|c| c.attackers.is_empty()));
}

/// P1 attacks P0 with `attacker`; to P0's first block question.
fn attacked_by(cards: &[&str], attacker: &str, mine: &[&str]) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = scenario(2, cards);
    let a = sc.card(P1, Zone::Battlefield, attacker);
    let blockers = sc.cards(P0, Zone::Battlefield, mine);
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, ChoiceKind::DeclareAttackers, a);
    attack(&mut s, P0);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    (s, a, blockers)
}

// CR 509.1c and its example (2026-11-06): a creature that "blocks if able" and one with no
// abilities against a menace attacker — both must block it (one alone breaks menace;
// neither breaks the requirement).
#[test]
fn cr_509_1c_example_menace_and_blocks_if_able() {
    let (mut s, brute, b) = attacked_by(
        &[SENTRY, BRUTE, PLAIN],
        "Test Menace Brute",
        &["Test Eager Sentry", "Test Plain Bear"],
    );
    assert_eq!(s.options().first().and_then(about), Some(b[0]));
    assert_eq!(min(&s), 1, "the sentry must block");
    let v = engine_core::player_view(&s.st, P0);
    let p = v.declaration_rules.clone().unwrap();
    assert!(p.rules.attackers[0].menace);
    assert_eq!(p.rules.judge(&[Some(0), Some(0)]), Ok(()));
    assert_eq!(
        p.rules.judge(&[Some(0), None]),
        Err(Refusal::Menace { attacker: brute })
    );
    assert!(matches!(
        p.rules.judge(&[None, Some(0)]),
        Err(Refusal::Menace { .. })
    ));
    assert!(matches!(
        p.rules.judge(&[None, None]),
        Err(Refusal::Requirements {
            obeyed: 0,
            possible: 1
        })
    ));
    // The preview: both, each with its one block.
    assert_eq!(v.declaration.len(), 2);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.options().first().and_then(about), Some(b[1]));
    assert_eq!(min(&s), 1, "the plain bear must block too (menace)");
    s.respond(Response::Pick(vec![0]));
    let blocked = &s.st.combat.as_ref().unwrap().attackers[0].blockers;
    assert_eq!(blocked.len(), 2);
}

// CR 702.111b: one creature that could block a menace attacker isn't asked (alone it may
// not), and no declaration is ever undone.
#[test]
fn cr_702_111b_a_lone_blocker_of_menace_is_not_asked() {
    let mut sc = scenario(2, &[BRUTE, PLAIN]);
    let a = sc.card(P1, Zone::Battlefield, "Test Menace Brute");
    sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    to_question(&mut s, ChoiceKind::DeclareAttackers, a);
    attack(&mut s, P0);
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareBlockers || s.st.turn.step == Step::EndOfCombat
    });
    assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
    assert_eq!(
        s.count(|e| matches!(e, Event::BlockDeclarationIllegal { .. })),
        0
    );
}

// CR 509.1c: "all creatures able to block it do so" — each creature able to block it must.
#[test]
fn cr_509_1c_all_able_to_block_it_do_so() {
    let (mut s, lure, b) = attacked_by(
        &[LURE, PLAIN],
        "Test Lure Beast",
        &["Test Plain Bear", "Test Plain Bear"],
    );
    for blocker in &b {
        assert_eq!(s.options().first().and_then(about), Some(*blocker));
        assert_eq!(min(&s), 1);
        s.pick(
            "block the lure",
            |_, o| matches!(o, OptionDesc::Block { attacker, .. } if *attacker == lure),
        );
    }
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].blockers, b);
}

// CR 509.1c: "must be blocked if able" — one blocker obeys it; then the rest are free.
#[test]
fn cr_509_1c_must_be_blocked() {
    let (mut s, _, b) = attacked_by(
        &[DECOY, PLAIN],
        "Test Decoy",
        &["Test Plain Bear", "Test Plain Bear"],
    );
    assert_eq!(s.options().first().and_then(about), Some(b[0]));
    assert_eq!(min(&s), 0, "the second could block it instead");
    no(&mut s);
    assert_eq!(s.options().first().and_then(about), Some(b[1]));
    assert_eq!(min(&s), 1, "now this one must");
    s.respond(Response::Pick(vec![0]));
}

// CR 509.1c: "target creature blocks this creature this turn if able" (a lasting effect).
#[test]
fn cr_509_1c_target_creature_blocks_this_creature() {
    let mut sc = scenario(2, &[PROVOKER, PLAIN]);
    let elf = sc.card(P1, Zone::Battlefield, "Test Provoker");
    sc.card(P1, Zone::Battlefield, "Forest");
    let other = sc.card(P1, Zone::Battlefield, "Test Plain Bear");
    let bear = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.activate("Test Provoker");
    s.target_object(bear).pay().pass_all();
    to_question(&mut s, ChoiceKind::DeclareAttackers, elf);
    attack(&mut s, P0);
    to_question(&mut s, ChoiceKind::DeclareAttackers, other);
    attack(&mut s, P0);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    assert_eq!(min(&s), 1);
    // Only blocking the provoker obeys the requirement.
    let opts: Vec<&OptionDesc> = s.options().iter().collect();
    assert_eq!(
        opts,
        [&OptionDesc::Block {
            blocker: bear,
            attacker: elf
        }]
    );
    let v = engine_core::player_view(&s.st, P0);
    assert!(
        v.declaration_rules.unwrap().rules.creatures[0]
            .duties
            .contains(&Duty::BlocksAttackerIfAble {
                attacker: elf,
                source: elf
            })
    );
}

// The preview's promise (D-094): a plan made from the first question with the rules in the
// view (`example`) is legal and accepted creature by creature.
#[test]
fn a_plan_from_the_rules_is_accepted() {
    let mut sc = scenario(4, &[COMPANION, BERSERKER, PLAIN]);
    let mine = sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Companion", "Test Berserker", "Test Plain Bear"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(goaded(sc.build(), mine[2], &[P2]));
    to_question(&mut s, ChoiceKind::DeclareAttackers, mine[0]);
    let v = engine_core::player_view(&s.st, P0);
    let p = v.declaration_rules.unwrap();
    let plan: Vec<Answer> = p.rules.example(&[]).expect("a legal declaration");
    assert_eq!(p.rules.judge(&plan), Ok(()));
    for (c, a) in p.rules.creatures.iter().zip(&plan) {
        assert_eq!(s.options().first().and_then(about), Some(c.creature));
        let pick = a.map(|k| {
            s.options()
                .iter()
                .position(|o| *o == c.choices[k].option)
                .expect("offered")
        });
        s.respond(Response::Pick(pick.into_iter().collect()));
    }
    assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
}

// Invariant 15: what doesn't compile stays named.
#[test]
fn what_is_not_built_stays_blocked() {
    let alone_block = "Name:Test Shy\nManaCost:W\nTypes:Creature Cat\nPT:1/1\n\
        K:CARDNAME can't attack or block alone.\nOracle:This creature can't attack or block alone.";
    // D-1816 handles a single companion, not a minimum of two others.
    assert!(forge_test_blockers(alone_block).is_empty());
    let two_others = alone_block.replace("alone", "unless two other creatures do");
    assert!(
        forge_test_blockers(&two_others)
            .iter()
            .any(|b| b.contains("unless two other creatures do"))
    );
    let must_attack_you = "Name:Test Grudge\nManaCost:R\nTypes:Creature Ogre\nPT:1/1\n\
        S:Mode$ MustAttack | ValidCreature$ Card.Self | MustAttack$ CardOwner | Description$ Text.\nOracle:Text.";
    assert!(
        forge_test_blockers(must_attack_you)
            .iter()
            .any(|b| b.contains("MustAttack.MustAttack"))
    );
    let goad_forever = "Name:Test Grudge Goad\nManaCost:R\nTypes:Sorcery\n\
        A:SP$ Goad | ValidTgts$ Creature | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    assert!(
        forge_test_blockers(goad_forever)
            .iter()
            .any(|b| b.contains("Goad.Duration"))
    );
}

const DECORUM: &str = "Name:Test Decorum\nManaCost:R\nTypes:Sorcery\n\
    A:SP$ Goad | Defined$ Valid Creature.YouDontCtrl | SpellDescription$ Goad all creatures you don't control.\n\
    Oracle:Goad all creatures you don't control.";

// CR 701.15a: "goad all creatures you don't control" — each one that matches as it resolves,
// by the spell's controller; on P1's turn its creature must attack P2, not P0.
#[test]
fn cr_701_15a_goad_all() {
    let mut sc = scenario(3, &[DECORUM, PLAIN]);
    sc.card(P0, Zone::Battlefield, "Mountain");
    sc.card(P0, Zone::Hand, "Test Decorum");
    let mine = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Plain Bear");
    let third = sc.card(P2, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Decorum").pay().pass_all();
    assert!(s.st.object(mine).goaded.is_empty());
    assert_eq!(s.st.object(theirs).goaded, [P0]);
    assert_eq!(s.st.object(third).goaded, [P0]);
    drive_until(&mut s, |s| s.st.turn.active == P1);
    to_question(&mut s, ChoiceKind::DeclareAttackers, theirs);
    assert_eq!((min(&s), defenders(&s)), (1, vec![P2]));
}

const RALLY: &str = "Name:Test Rally Cry\nManaCost:R\nTypes:Sorcery\n\
    A:SP$ Effect | StaticAbilities$ MustAtk | SpellDescription$ Creatures you control with power 2 or less attack this turn if able.\n\
    SVar:MustAtk:Mode$ MustAttack | ValidCreature$ Creature.YouCtrl+powerLE2 | Description$ Creatures you control with power 2 or less attack this turn if able.\n\
    Oracle:Creatures you control with power 2 or less attack this turn if able.";
const HASTY: &str =
    "Name:Test Hasty Imp\nManaCost:R\nTypes:Creature Imp\nPT:1/1\nK:Haste\nOracle:Haste";
const GROW: &str = "Name:Test Grow\nManaCost:G\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +3 | SpellDescription$ Target creature gets +3/+3 until end of turn.\n\
    Oracle:Target creature gets +3/+3 until end of turn.";

// CR 611.2c (2026-11-06): "A continuous effect generated by the resolution of a spell or
// ability that doesn't modify the characteristics or change the controller of any objects
// modifies the rules of the game, so it can affect objects that weren't affected when that
// continuous effect began." A requirement to attack changes no characteristics: the creatures
// it applies to are the ones that match when attackers are declared — a creature that entered
// afterwards must attack, one that stopped matching needn't (not locked in, unlike "+1/+1").
#[test]
fn cr_611_2c_attack_this_turn_if_able_is_not_locked_in() {
    let mut sc = scenario(2, &[RALLY, HASTY, GROW, PLAIN]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Forest"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Rally Cry", "Test Hasty Imp", "Test Grow"],
    );
    let stays = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    let grown = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Rally Cry").pay().pass_all();
    s.cast("Test Hasty Imp").pay().pass_all();
    let imp = s
        .find(P0, Zone::Battlefield, "Test Hasty Imp")
        .expect("the imp");
    s.cast("Test Grow");
    s.target_object(grown).pay().pass_all();
    to_question(&mut s, ChoiceKind::DeclareAttackers, stays);
    assert_eq!(min(&s), 1, "matched when it resolved and still does");
    attack(&mut s, P1);
    to_question(&mut s, ChoiceKind::DeclareAttackers, grown);
    assert_eq!(min(&s), 0, "power 5 now: no longer one of them");
    no(&mut s);
    to_question(&mut s, ChoiceKind::DeclareAttackers, imp);
    assert_eq!(
        min(&s),
        1,
        "entered after the effect began: it applies all the same"
    );
    attack(&mut s, P1);
}

// D-688. See docs/rules-notes/d688-required-block.md.
const DRILL: &str = "Name:Test Drill School\nManaCost:1\nTypes:Enchantment Class\n\
 K:Class:2:0:AddTrigger$ Lesson\n\
 SVar:Lesson:Mode$ Attacks | ValidCard$ Creature.YouCtrl+Elf | TriggerZones$ Battlefield | Execute$ Pull | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Pull:DB$ MustBlock | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | DefinedAttacker$ TriggeredAttackerLKICopy | BlockAllDefined$ True | Duration$ UntilEndOfCombat\n\
 K:Class:3:2:AddStaticAbility$ Practice\n\
 SVar:Practice:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const CADET: &str = "Name:Test Cadet\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const SCRAP: &str = "Name:Test Scrap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";

fn drill(drill: &str, cadet: &str) -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    assert!(
        forge_test_blockers(drill).is_empty(),
        "{:?}",
        forge_test_blockers(drill)
    );
    let mut sc = scenario(2, &[drill, cadet, PLAIN, SCRAP]);
    let school = sc.card(P1, Zone::Battlefield, "Test Drill School");
    let elf = sc.card(P1, Zone::Battlefield, "Test Cadet");
    let other = sc.card(P1, Zone::Battlefield, "Test Plain Bear");
    let bear = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    sc.card(P1, Zone::Hand, "Test Scrap");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.activate("Test Drill School").pass_all();
    to_question(&mut s, ChoiceKind::DeclareAttackers, elf);
    attack(&mut s, P0);
    attack(&mut s, P0);
    (s, school, elf, other, bear)
}

#[test]
fn a_block_requirement_uses_the_attacker_even_after_the_trigger_source_is_lost() {
    for combat in [true, false] {
        let drill_text = if combat {
            DRILL.to_string()
        } else {
            DRILL.replace(" | BlockAllDefined$ True | Duration$ UntilEndOfCombat", "")
        };
        let (mut s, school, elf, _, bear) = drill(&drill_text, CADET);
        let text = card_model::describe::rules_text(s.st.card_def(school)).join(" ");
        assert!(
            text.contains("up to one target creature blocks it this"),
            "{text}"
        );
        assert_eq!(min(&s), 0);
        s.target_object(bear);
        s.cast("Test Scrap")
            .target_object(school)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.count(|e|matches!(e,Event::BlockRequired{attacker,blocker,this_combat} if *attacker==elf&&*blocker==bear&&*this_combat==combat)),1);
        let mut other =
            harness::script::Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut other] {
            drive_until(g, |g| g.kind() == ChoiceKind::DeclareBlockers);
            assert_eq!(min(g), 1);
            assert_eq!(
                g.options(),
                &[OptionDesc::Block {
                    blocker: bear,
                    attacker: elf
                }]
            );
            let rules = engine_core::player_view(&g.st, P0)
                .declaration_rules
                .unwrap();
            assert!(
                rules.rules.creatures[0]
                    .duties
                    .contains(&Duty::BlocksAttackerIfAble {
                        attacker: elf,
                        source: school
                    })
            );
            let mut st = g.st.clone();
            use engine_core::actions::{GameAction, execute};
            execute(&mut st, GameAction::EndCombat);
            assert_eq!(st.block_requirements.is_empty(), combat);
            execute(&mut st, GameAction::ExpireEndOfTurn);
            assert!(st.block_requirements.is_empty());
        }
        assert_eq!(s.st.state_hash(), other.st.state_hash());
    }
}
#[test]
fn skipping_the_target_losing_the_attacker_and_flying_never_force_another_block() {
    for case in ["skip", "remove", "fly"] {
        let creature = if case == "fly" {
            CADET.replace("Oracle:", "K:Flying\nOracle:Flying")
        } else {
            CADET.into()
        };
        let (mut s, _, elf, other, bear) = drill(DRILL, &creature);
        if case == "skip" {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(bear);
            if case == "remove" {
                s.cast("Test Scrap").target_object(elf).pay().pass_all();
            }
        }
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        assert_eq!(min(&s), 0);
        assert!(s.options().contains(&OptionDesc::Block {
            attacker: other,
            blocker: bear
        }));
        assert_eq!(s.st.block_requirements.len(), usize::from(case == "fly"));
    }
}
#[test]
fn reject_different_block_pairs_and_durations() {
    for bad in [
        DRILL.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
        DRILL.replace("TargetMax$ 1", "TargetMax$ 2"),
        DRILL.replace("UntilEndOfCombat", "Permanent"),
        DRILL.replace("BlockAllDefined$ True", "BlockAllDefined$ False"),
        DRILL.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        DRILL.replace("Attacks", "Blocks"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_may_block_instruction_is_optional_on_resolution_after_a_required_target() {
    let trigger = DRILL
        .replace("Secondary$ True", "OptionalDecider$ You | Secondary$ True")
        .replace(" | TargetMin$ 0 | TargetMax$ 1", "")
        .replace(" | BlockAllDefined$ True | Duration$ UntilEndOfCombat", "");
    for accept in [true, false] {
        let (mut s, school, elf, _, bear) = drill(&trigger, CADET);
        let text = card_model::describe::rules_text(s.st.card_def(school)).join(" ");
        assert!(
            text.contains("you may have target creature block it this turn if able"),
            "{text}"
        );
        assert_eq!(min(&s), 1);
        s.target_object(bear).pass_all();
        s.pick("block", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        assert_eq!(min(&s), usize::from(accept));
        if accept {
            assert_eq!(
                s.options(),
                &[OptionDesc::Block {
                    blocker: bear,
                    attacker: elf
                }]
            );
        }
    }
}
