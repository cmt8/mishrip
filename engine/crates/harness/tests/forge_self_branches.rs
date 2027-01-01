//! D-234. Invented scripts. See docs/rules-notes/d234-self-branches.md.
use card_model::{CounterKind as C, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Jewel";
const OTHER: &str = "Name:Test Blade\nManaCost:U\nTypes:Creature Knight\nPT:4/4\nOracle:";
const KILL: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GLOW: &str = "Name:Test Glow\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Cut\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ CHARGE | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const BRANCH: &str = "A:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Now | SpellDescription$ Text.\nSVar:Now:DB$ Branch | BranchConditionSVar$ Ready | TrueSubAbility$ Clear\nSVar:Ready:Count$Valid Card.Self+counters_GE3_CHARGE\nSVar:Clear:DB$ RemoveCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ All | SubAbility$ Gift\nSVar:Gift:DB$ GainLife | LifeAmount$ 4";
fn creature(ability: &str) -> String {
    format!("Name:{NAME}\nManaCost:1\nTypes:Creature Wizard\nPT:2/2\n{ability}\nOracle:Text.")
}
fn game(card: &str, step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, OTHER, KILL, GLOW, CUT], &[]),
        234,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.turn(A, step);
    (sc, source)
}
fn attack(s: &mut Script) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
    );
}
fn can_block(s: &Script, object: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==object))
}

#[test]
fn cr_608_2c_count_after_making_the_change_on_the_same_permanent() {
    let (mut sc, id) = game(&creature(BRANCH), Step::PrecombatMain);
    let other = sc.card(A, Battlefield, NAME);
    sc.counters(other, C::CHARGE, 4);
    let mut s = Script::new(sc.build());
    for (n, life) in [(1, 40), (2, 40), (0, 44)] {
        s.activate(NAME).pass_all();
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), n);
        assert_eq!(s.st.player(A).life, life);
    }
    assert_eq!(s.st.object(other).counters_of(C::CHARGE), 4);
}
#[test]
fn cr_608_2h_source_that_left_uses_its_last_known_total() {
    for n in [2, 3] {
        let (mut sc, id) = game(&creature(BRANCH), Step::PrecombatMain);
        sc.counters(id, C::CHARGE, n);
        sc.card(A, Hand, "Test Break");
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .cast("Test Break")
            .target_object(id)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, if n == 2 { 40 } else { 44 });
    }
}
#[test]
fn cr_701_transform_only_after_the_threshold() {
    let card=creature(BRANCH).replace("DB$ GainLife | LifeAmount$ 4","DB$ SetState | Defined$ Self | Mode$ Transform").replace("Oracle:Text.","AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Pearl\nManaCost:no cost\nTypes:Creature Wizard\nPT:4/4\nOracle:");
    let (mut sc, id) = game(&card, Step::PrecombatMain);
    sc.counters(id, C::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pass_all();
    assert_eq!(chars(&s.st, id).name, "Test Pearl");
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
}
#[test]
fn cr_602_5_trailing_self_checks_this_power() {
    let def = creature(
        "A:AB$ GainLife | Cost$ T | IsPresent$ Card.powerGE3+Self | LifeAmount$ 2 | SpellDescription$ Text.",
    );
    for n in [0, 1] {
        let (mut sc, id) = game(&def, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Blade");
        if n != 0 {
            sc.counters(id, C::PlusOne, 1);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
            n == 1
        );
        if n != 0 {
            s.activate(NAME).pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn cr_611_3_affected_permanent_rechecks_its_type() {
    let def = "Name:Test Jewel\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Card.Self+nonCreature | AddKeyword$ Hexproof | Description$ Text.\nS:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE1_CHARGE | AddType$ Creature | SetPower$ 2 | SetToughness$ 2 | Description$ Text.\nOracle:Text.";
    for becomes in [false, true] {
        let (mut sc, id) = game(def, Step::PrecombatMain);
        if becomes {
            sc.counters(id, C::CHARGE, 1);
        }
        let s = Script::new(sc.build());
        assert_eq!(chars(&s.st, id).has(Keyword::Hexproof), !becomes);
    }
}

#[test]
fn cr_509_1b_check_counters_when_declaring_blocks() {
    let card = creature(
        "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self+counters_GE1_CHARGE | Secondary$ True | Description$ Text.",
    );
    for remove in [true, false] {
        let (mut sc, id) = game(&card, Step::BeginningOfCombat);
        sc.counters(id, C::CHARGE, 1);
        sc.card(B, Battlefield, "Test Blade");
        sc.card(A, Hand, "Test Cut");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s);
        if remove {
            s.cast("Test Cut").target_object(id).pass_all();
        }
        s.pass_all();
        assert_eq!(can_block(&s, id), remove);
    }
}
#[test]
fn cr_509_1b_an_attached_aura_qualifies_its_own_creature() {
    let card =
        creature("S:Mode$ CantBlockBy | ValidAttacker$ Card.Self+enchanted | Description$ Text.");
    let (mut sc, id) = game(&card, Step::BeginningOfCombat);
    let aura = sc.card(A, Battlefield, "Test Glow");
    sc.attach(aura, id);
    let other = sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Blade");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s);
    attack(&mut s);
    s.pass_all();
    assert!(!can_block(&s, id));
    assert!(can_block(&s, other));
}
#[test]
fn cr_509_1b_attacking_alone_is_checked_at_blocks() {
    let card = creature(
        "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self+attacking | IsPresent$ Card.Other+attacking | PresentCompare$ EQ0 | Description$ Text.",
    );
    for remove in [true, false] {
        let (mut sc, id) = game(&card, Step::BeginningOfCombat);
        let other = sc.card(A, Battlefield, "Test Blade");
        sc.card(B, Battlefield, "Test Blade");
        sc.card(A, Hand, "Test Break");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s);
        attack(&mut s);
        if remove {
            s.cast("Test Break").target_object(other).pass_all();
        }
        s.pass_all();
        assert_eq!(can_block(&s, id), !remove);
    }
}
fn combat(s: &mut Script) {
    s.pass_all();
    attack(s);
    for _ in 0..20 {
        if s.st.turn.step == Step::PostcombatMain {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            _ => panic!("{:?}", s.kind()),
        };
    }
    panic!("combat did not finish");
}
#[test]
fn cr_615_prevent_only_combat_damage_while_this_has_the_counter() {
    let card = creature(
        "R:Event$ DamageDone | IsCombat$ True | ValidSource$ Card.Self+counters_GE1_CHARGE | Prevent$ True | Description$ Text.",
    );
    for prevent in [true, false] {
        let (mut sc, id) = game(&card, Step::BeginningOfCombat);
        if prevent {
            sc.counters(id, C::CHARGE, 1);
        }
        let mut s = Script::new(sc.build());
        combat(&mut s);
        assert_eq!(s.st.player(B).life, if prevent { 40 } else { 38 });
    }
}
#[test]
fn cr_603_check_combat_damage_source_before_triggering() {
    let card = creature(
        "T:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Card.Self+counters_EQ0_CHARGE | ValidTarget$ Player | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 3",
    );
    for have in [true, false] {
        let (mut sc, id) = game(&card, Step::BeginningOfCombat);
        if have {
            sc.counters(id, C::CHARGE, 1);
        }
        let mut s = Script::new(sc.build());
        combat(&mut s);
        assert_eq!(s.st.player(A).life, if have { 40 } else { 43 });
    }
}
#[test]
fn block_unsupported_qualifiers() {
    for text in [
 BRANCH.replace("GE3_CHARGE","GE3_CHARGE+Creature"),
 BRANCH.replace("GE3_CHARGE","GE3_CHARGE,Artifact"),
 "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self+Other | Description$ Text.".into(),
 "A:AB$ GainLife | Cost$ T | IsPresent$ Card.powerGE3+Self | PresentZone$ Graveyard | LifeAmount$ 2 | SpellDescription$ Text.".into(),
 "R:Event$ DamageDone | ValidSource$ Card.Self+counters_GE1_CHARGE | Prevent$ True | Description$ Text.".into(),
 ]{assert!(!forge_test_blockers(&creature(&text)).is_empty(),"{text}");}
}

#[test]
fn cr_602_mana_activation_tests_this_objects_type() {
    let card = creature(
        "A:AB$ Mana | Cost$ T | Produced$ U | IsPresent$ Creature.Self | SpellDescription$ Text.",
    );
    for is_creature in [true, false] {
        let text = if is_creature {
            card.clone()
        } else {
            card.replace("Types:Creature Wizard\nPT:2/2", "Types:Artifact")
        };
        let (mut sc, id) = game(&text, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Blade");
        let s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id)),
            is_creature
        );
    }
}
