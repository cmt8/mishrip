//! D-1575. See docs/rules-notes/d1575-combat-damage-watch.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TRAINER: &str = "Name:Test Dusk Trainer\nManaCost:0\nTypes:Creature Cat Wizard\nPT:1/2\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Teach | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Teach:DB$ Pump | ValidTgts$ Creature | KW$ Deathtouch | SubAbility$ Wait\n\
SVar:Wait:DB$ Effect | RememberObjects$ Targeted | Triggers$ Hit | Duration$ UntilEndOfCombat\n\
SVar:Hit:Mode$ DamageDone | ValidSource$ Creature.IsRemembered | ValidTarget$ Player | Execute$ Learn | CombatDamage$ True | TriggerDescription$ Text.\n\
SVar:Learn:DB$ AlterAttribute | Defined$ EffectSource | Attributes$ Prepared\n\
AlternateMode:Prepare\nOracle:Whenever you attack, target creature gains deathtouch until end of turn. Whenever that creature deals combat damage to a player this combat, this creature becomes prepared.\n\nALTERNATE\n\n\
Name:Test Dusk Lesson\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOTH: &str = "Name:Test Dusk Moth\nManaCost:U\nTypes:Creature Insect\nPT:2/2\nK:Double Strike\nOracle:Double strike";
const BACK: &str = "Name:Test Dusk Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TRAINER, MOTH, BACK], &[]),
        1575,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Dusk Trainer");
    let moth = sc.card(A, Battlefield, "Test Dusk Moth");
    sc.card(A, Hand, "Test Dusk Mist");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .respond(Response::Pick(vec![]))
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: moth,
                defender: B,
            }
        });
    (s, source, moth)
}
fn to_step(s: &mut Script, step: Step) {
    for _ in 0..35 {
        if s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn the_first_strike_spell_can_be_cast_before_the_second_watch_triggers() {
    let (mut s, trainer, moth) = attack();
    let words = rules_text(s.st.card_def(trainer)).join(" ");
    assert!(
        words.contains("Whenever that creature deals combat damage to a player this combat, this creature becomes prepared."),
        "{words}"
    );
    s.target_object(moth).pass_all();
    assert!(chars(&s.st, moth).has(Keyword::Deathtouch));
    let public = player_view(&s.st, B);
    assert_eq!(public.delayed.len(), 1);
    assert!(public.delayed[0].until_end_of_combat && !public.delayed[0].until_end_of_turn);
    assert_eq!(public.delayed[0].objects, [moth]);
    assert_eq!(public.delayed[0].source, Some(trainer));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        to_step(g, Step::CombatDamage);
        g.pass_all();
        assert!(g.st.prepared.contains_key(&trainer));
        assert!(!g.st.prepared.contains_key(&moth));
        g.cast("Test Dusk Lesson").pass_all();
        assert!(!g.st.prepared.contains_key(&trainer));
        to_step(g, Step::EndOfCombat);
        assert!(g.st.prepared.contains_key(&trainer));
        assert_eq!(g.st.player(B).life, 16);
        assert_eq!(g.st.delayed.len(), 1);
        to_step(g, Step::PostcombatMain);
        assert!(g.st.delayed.is_empty());
        assert!(chars(&g.st, moth).has(Keyword::Deathtouch));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_attacker_is_not_the_remembered_creature_and_the_damage_does_not_count() {
    let (mut s, trainer, moth) = attack();
    s.target_object(trainer).pass_all();
    assert!(!chars(&s.st, moth).has(Keyword::Deathtouch));
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::DelayedCreated {
            until_end_of_combat: true,
            every_time: true,
            ..
        }
    )));
    to_step(&mut s, Step::PostcombatMain);
    assert!(s.st.delayed.is_empty() && s.st.prepared.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::DelayedEnded { .. })), 1);
}
#[test]
fn a_departed_source_cannot_prepare_and_an_illegal_target_creates_no_watch() {
    for bounce_source in [true, false] {
        let (mut s, trainer, moth) = attack();
        s.target_object(moth)
            .cast("Test Dusk Mist")
            .target_object(if bounce_source { trainer } else { moth })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(bounce_source));
        to_step(&mut s, Step::PostcombatMain);
        assert!(s.st.delayed.is_empty() && s.st.prepared.is_empty());
    }
}
#[test]
fn unbound_recipient_duration_or_damage_scope_stays_blocked() {
    let wrong_dealer = TRAINER.replace(
        "becomes prepared.",
        "becomes prepared. That creature deals 2 damage to each opponent.",
    );
    assert!(
        forge_test_blockers(&wrong_dealer)
            .iter()
            .any(|e| e == "oracle:that one deals damage")
    );
    for bad in [
        TRAINER.replace("Defined$ EffectSource", "Defined$ Self"),
        TRAINER.replace("Duration$ UntilEndOfCombat", "Duration$ UntilYourNextTurn"),
        TRAINER.replace("CombatDamage$ True", "CombatDamage$ False"),
        TRAINER.replace("Creature.IsRemembered", "Creature"),
        TRAINER.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
