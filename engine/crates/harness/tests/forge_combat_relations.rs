//! D-202. Creatures attacking and blocking in multiplayer games.
//! Invented Forge scripts. See docs/rules-notes/d202-combat-relations.md.

use engine_core::layers::{chars, controller_of};
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const SCOUT: &str = "Name:Test Sortie Patrol\nManaCost:G\nTypes:Creature Warrior\nPT:2/2\nOracle:";
const HIDDEN: &str =
    "Name:Test Sortie Fog\nManaCost:G\nTypes:Creature Ogre\nPT:1/1\nK:Shroud\nOracle:Shroud";
const WALKER: &str = "Name:Test Sortie Watcher\nManaCost:2 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Sortie Transfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Sortie Remove\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(players: u8, extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SCOUT, HIDDEN, WALKER, TAKE, KILL, extra], &[]),
        202,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}

fn attack(s: &mut Script, player: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==player),
    );
}

fn walker(s: &mut Script, id: ObjectId) {
    s.pick(
        "attack walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==id),
    );
}

fn block(s: &mut Script, who: ObjectId) {
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==who),
    );
}

fn targets(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

fn attack_trigger(effect: &str) -> String {
    format!(
        "Name:Test Sortie Runner\nManaCost:G\nTypes:Creature Elf\nPT:2/2\n\
        T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Trig | TriggerDescription$ Text.\n\
        SVar:Trig:DB$ {effect}\nOracle:Text."
    )
}

#[test]
fn cr_508_5_and_608_2b_keep_the_defender_and_recheck_control() {
    for (name, change) in [
        ("ControlledBy TriggeredDefendingPlayer", false),
        ("DefenderCtrl", true),
    ] {
        let card = attack_trigger(&format!("Tap | ValidTgts$ Artifact.{name},Creature.{name}"));
        let mut sc = game(3, &card);
        let runner = sc.card(A, Battlefield, "Test Sortie Runner");
        let victim = sc.card(B, Battlefield, "Test Sortie Patrol");
        let pw = sc.card(B, Battlefield, "Test Sortie Watcher");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 3);
        sc.card(B, Battlefield, "Test Sortie Fog");
        sc.card(C, Battlefield, "Test Sortie Patrol");
        sc.card(
            A,
            Hand,
            if change {
                "Test Sortie Transfer"
            } else {
                "Test Sortie Remove"
            },
        );
        let mut s = Script::new(sc.build());
        s.pass_all();
        walker(&mut s, pw);
        assert_eq!(targets(&s), vec![victim]);
        s.target_object(victim);
        if change {
            s.cast("Test Sortie Transfer").target_object(victim);
        } else {
            s.cast("Test Sortie Remove").target_object(runner);
        }
        s.pass_all().pass_all();
        assert_eq!(controller_of(&s.st, victim), if change { A } else { B });
        assert_eq!(s.st.object(victim).tapped, !change);
    }
}

#[test]
fn cr_508_5a_an_instruction_sees_only_this_attacks_defender() {
    let card = attack_trigger(
        "TapAll | ValidCards$ Creature.ControlledBy TriggeredDefendingPlayer | SubAbility$ Gain\n\
           SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$Valid Creature.DefenderCtrl",
    );
    let mut sc = game(3, &card);
    sc.card(A, Battlefield, "Test Sortie Runner");
    let first = sc.card(B, Battlefield, "Test Sortie Patrol");
    let second = sc.card(B, Battlefield, "Test Sortie Fog");
    let other = sc.card(C, Battlefield, "Test Sortie Patrol");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.st.object(first).tapped && s.st.object(second).tapped);
    assert!(!s.st.object(other).tapped);
}

#[test]
fn cr_508_1_the_declared_set_survives_removal_and_spans_defenders() {
    let card = "Name:Test Sortie Log\nManaCost:G\nTypes:Enchantment\n\
        T:Mode$ AttackersDeclared | ValidAttackers$ Warrior.YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerObjectsAttackers$Amount\nOracle:Text.";
    let mut sc = game(3, card);
    sc.card(A, Battlefield, "Test Sortie Log");
    let gone = sc.card(A, Battlefield, "Test Sortie Patrol");
    sc.card(A, Battlefield, "Test Sortie Patrol");
    sc.card(A, Battlefield, "Test Sortie Fog");
    sc.card(A, Hand, "Test Sortie Remove");
    let mut s = Script::new(sc.build());
    s.pass_all();
    for p in [B, C, B] {
        attack(&mut s, p);
    }
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Sortie Remove")
        .target_object(gone)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn cr_509_1h_count_the_remaining_blockers_of_this_attacker() {
    let card = "Name:Test Sortie Tactics\nManaCost:G\nTypes:Enchantment\n\
        T:Mode$ AttackerBlocked | ValidCard$ Warrior.YouCtrl | TriggerZones$ Battlefield | Execute$ Growth | TriggerDescription$ Text.\n\
        SVar:Growth:DB$ Pump | Defined$ TriggeredAttacker | NumAtt$ X\nSVar:X:Count$Valid Creature.blockingTriggeredAttacker/Times.2\nOracle:Text.";
    for remaining in [0, 1] {
        let mut sc = game(2, card);
        sc.card(A, Battlefield, "Test Sortie Tactics");
        let first = sc.card(A, Battlefield, "Test Sortie Patrol");
        let other = sc.card(A, Battlefield, "Test Sortie Fog");
        sc.card(A, Hand, "Test Sortie Remove");
        let gone = sc.card(B, Battlefield, "Test Sortie Patrol");
        sc.card(B, Battlefield, "Test Sortie Patrol");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        attack(&mut s, B);
        s.pass_all();
        block(&mut s, first);
        block(&mut s, if remaining == 1 { first } else { other });
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Sortie Remove")
            .target_object(gone)
            .pass_all()
            .pass_all();
        assert_eq!(chars(&s.st, first).power, Some(2 + remaining * 2));
    }
}

#[test]
fn cr_506_4_target_only_a_current_blocker_of_the_source() {
    let card = "Name:Test Sortie Warden\nManaCost:G\nTypes:Creature Warrior\nPT:3/4\n\
        A:AB$ Tap | Cost$ 0 | ValidTgts$ Creature.Green+blockingSource | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = game(2, card);
    let first = sc.card(A, Battlefield, "Test Sortie Warden");
    let other = sc.card(A, Battlefield, "Test Sortie Patrol");
    sc.card(A, Hand, "Test Sortie Remove");
    let one = sc.card(B, Battlefield, "Test Sortie Patrol");
    sc.card(B, Battlefield, "Test Sortie Patrol");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    attack(&mut s, B);
    s.pass_all();
    block(&mut s, first);
    block(&mut s, other);
    s.activate("Test Sortie Warden");
    assert_eq!(targets(&s), vec![one]);
    s.target_object(one)
        .cast("Test Sortie Remove")
        .target_object(first)
        .pass_all()
        .pass_all();
    assert!(!s.st.object(one).tapped);
}

#[test]
fn cr_508_1b_attacking_you_and_attacking_your_walker_are_distinct() {
    for (relation, expected) in [("attackingYou", 1), ("attackingYouOrYourPW", 2)] {
        let card = format!(
            "Name:Test Sortie Report\nManaCost:0\nTypes:Instant\n\
           A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.{relation}\nOracle:Text."
        );
        let mut sc = game(3, &card);
        sc.cards(
            A,
            Battlefield,
            &[
                "Test Sortie Patrol",
                "Test Sortie Patrol",
                "Test Sortie Patrol",
            ],
        );
        let pw = sc.card(B, Battlefield, "Test Sortie Watcher");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 3);
        sc.card(B, Hand, "Test Sortie Report");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        walker(&mut s, pw);
        attack(&mut s, C);
        s.pass().cast("Test Sortie Report").pass_all();
        assert_eq!(s.st.player(B).life, 40 + expected);
    }
}

#[test]
fn reject_unbound_or_malformed_qualifiers() {
    let other = attack_trigger("Tap | ValidTgts$ Creature.DefenderCtrl")
        .replace("Card.Self", "Creature.YouCtrl | TriggerZones$ Battlefield");
    assert!(!forge_test_blockers(&other).is_empty());
    for bad in [
        "ControlledBy TriggeredDefendingPlayer",
        "DefenderCtrl",
        "blockingTriggeredAttacker",
        "blockingSourceLKI",
        "attackingYou+blockingSource",
        "Green++blockingSource",
        "attackingYouOrYourPWLKI",
    ] {
        let t = format!(
            "Name:Test Sortie Halt\nManaCost:U\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature.{bad} | SpellDescription$ Text.\nOracle:Text."
        );
        assert!(!forge_test_blockers(&t).is_empty(), "{bad}");
    }
    for bad in [
        "TriggerObjectsAttackers$Amount",
        "Count$Valid Creature.DefenderCtrl,Creature.blockingSource",
    ] {
        let t = attack_trigger(&format!("GainLife | LifeAmount$ X\nSVar:X:{bad}"));
        assert!(!forge_test_blockers(&t).is_empty(), "{bad}");
    }
}

// D-1513. The attack is unconditional. Only the static grant needs a cast.
const BEAR: &str = "Name:Test Sortie Bear\nManaCost:0\nTypes:Creature Bear\nPT:5/6\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.wasCast | AddKeyword$ Haste & Ward:2 | Description$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Clash | TriggerDescription$ Text. | TargetMin$ 1 | TargetMax$ 1\n\
SVar:Clash:DB$ Fight | Defined$ Self | ValidTgts$ Creature.DefenderCtrl | TgtPrompt$ Choose creature\nOracle:Text.";

#[test]
fn cast_attacker_can_fight_only_a_creature_of_the_walkers_controller() {
    for transfer in [false, true] {
        let mut sc = game(3, BEAR);
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Sortie Bear");
        sc.card(A, Hand, "Test Sortie Transfer");
        let victim = sc.card(B, Battlefield, "Test Sortie Patrol");
        let pw = sc.card(B, Battlefield, "Test Sortie Watcher");
        sc.counters(pw, card_model::CounterKind::LOYALTY, 3);
        sc.card(B, Battlefield, "Test Sortie Fog");
        sc.card(C, Battlefield, "Test Sortie Patrol");
        let mut s = Script::new(sc.build());
        s.cast("Test Sortie Bear").pay().pass_all();
        let id = s.find(A, Battlefield, "Test Sortie Bear").unwrap();
        assert!(chars(&s.st, id).has(card_model::Keyword::Haste));
        s.pass_all().pass_all();
        walker(&mut s, pw);
        assert_eq!(targets(&s), vec![victim]);
        let mut s = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        assert_eq!(targets(&s), vec![victim]);
        s.target_object(victim);
        if transfer {
            s.cast("Test Sortie Transfer")
                .target_object(victim)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.objects.contains_key(&victim), transfer);
        assert_eq!(s.st.object(id).damage_marked, if transfer { 0 } else { 2 });
    }
}

#[test]
fn haste_and_ward_both_require_the_permanent_to_have_been_cast() {
    for cast in [true, false] {
        let mut sc = game(2, BEAR);
        sc.turn(A, Step::PrecombatMain);
        let start = sc.card(A, if cast { Hand } else { Battlefield }, "Test Sortie Bear");
        if !cast {
            sc.sick(start);
        }
        sc.card(B, Hand, "Test Sortie Remove");
        let mut s = Script::new(sc.build());
        if cast {
            s.cast("Test Sortie Bear").pay().pass_all();
        }
        let id = s.find(A, Battlefield, "Test Sortie Bear").unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(id))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("it was cast") && text.contains("ward"),
            "{text}"
        );
        assert_eq!(chars(&s.st, id).has(card_model::Keyword::Haste), cast);
        s.pass().cast("Test Sortie Remove").target_object(id).pay();
        assert_eq!(s.st.stack.len(), if cast { 2 } else { 1 });
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.objects.contains_key(&id), cast);
    }
}

#[test]
fn reject_mismatched_attack_counts_or_other_keyword_conditions() {
    for (old, new) in [
        ("TargetMin$ 1", "TargetMin$ 0"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("Card.wasCast", "Card.wasCast+nonToken"),
        ("DB$ Fight", "DB$ Tap"),
        ("Creature.DefenderCtrl", "Creature"),
    ] {
        assert!(
            !forge_test_blockers(&BEAR.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
