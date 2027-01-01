//! D-2265. An individual spell's caster can differ from its controller.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::{chars, controller_of},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OATH: &str = "Test Ash Oath";
const BELL: &str = "Test Ash Bell";
const GRANT: &str = "Name:Test Ash Oath
ManaCost:0
Types:Instant
A:SP$ Effect | StaticAbilities$ Curse | RememberObjects$ Caster & Valid Permanent.OppCtrl | SpellDescription$ Text.
SVar:Curse:Mode$ Continuous | Affected$ Permanent.IsRemembered | AddTrigger$ Strike
SVar:Strike:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player.OriginalHostRemembered | Execute$ Pay | TriggerDescription$ Text.
SVar:Pay:DB$ Sacrifice | SubAbility$ Pain
SVar:Pain:DB$ LoseLife | Defined$ TriggeredSourceController | LifeAmount$ 3
Oracle:Text.";
const PING: &str = "Name:Test Ash Bell\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Ash Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Ash Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Ash Fox
ManaCost:3
Types:Creature Fox
PT:2/2
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | OptionalDecider$ You | Execute$ Swap | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Swap:DB$ ControlSpell | Mode$ Exchange | Defined$ TriggeredSpellAbility | Remember$ True | SubAbility$ Redirect
SVar:Redirect:DB$ ChangeTargets | Defined$ TriggeredSpellAbility | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE2 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GRANT, PING, TAKE, COPY, FOX], &[]),
        2265,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.card(A, Hand, OATH);
    let bell = sc.card(B, Battlefield, BELL);
    (sc, bell)
}

fn grants(s: &Script, bell: ObjectId) -> usize {
    chars(&s.st, bell)
        .abilities
        .iter()
        .filter(|a| a.gained_from.is_some())
        .count()
}

#[test]
fn cr_611_2c_select_only_opposing_permanents_at_resolution_until_cleanup() {
    let (mut sc, bell) = scene();
    let mine = sc.card(A, Battlefield, BELL);
    sc.card(A, Hand, "Test Ash Loan");
    sc.turn(C, Step::PrecombatMain);
    sc.card(C, Hand, BELL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, OATH).unwrap())).join(" ");
    assert!(
        text.contains("the player who cast the granting spell") && text.contains("3 life"),
        "{text}"
    );
    s.pass().cast(OATH).pass_all();
    s.cast(BELL).pass_all();
    assert_eq!(grants(&s, s.find(C, Battlefield, BELL).unwrap()), 0);
    s.pass()
        .cast("Test Ash Loan")
        .target_object(bell)
        .pass_all();
    assert_eq!(controller_of(&s.st, bell), A);
    assert_eq!(grants(&s, mine), 0);
    assert_eq!(grants(&s, bell), 1);
    for _ in 0..20 {
        if s.st.turn.active == A {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(grants(&s, bell), 0);
}

#[test]
fn cr_113_2c_separate_grants_watch_their_own_caster_after_reload() {
    let (mut sc, bell) = scene();
    sc.card(A, Hand, OATH);
    sc.card(C, Hand, OATH);
    let mut s = Script::new(sc.build());
    s.cast(OATH).pass_all().cast(OATH).pass_all();
    s.pass().pass().cast(OATH).pass_all();
    assert_eq!(grants(&s, bell), 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        s.pass().activate(BELL).target_player(A).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderTriggers, B));
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
        assert!(s.find(B, Graveyard, BELL).is_some());
        assert_eq!(s.st.player(B).life, 34);
        assert_eq!(s.st.player(A).life, 39);
        assert_eq!(s.st.player(C).life, 40);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn cr_707_10_a_direct_spell_copy_grants_an_ability_with_no_matching_caster() {
    let (mut sc, bell) = scene();
    sc.card(A, Hand, "Test Ash Echo");
    let mut s = Script::new(sc.build());
    s.cast(OATH)
        .cast("Test Ash Echo")
        .target(OATH)
        .pass_all()
        .pass_all();
    assert_eq!(grants(&s, bell), 1);
    s.pass().activate(BELL).target_player(A).pass_all();
    assert_eq!(s.st.stack.len(), 1, "only the original spell");
    s.pass_all();
    assert_eq!(grants(&s, bell), 2);
    s.pass()
        .activate(BELL)
        .target_player(A)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert!(s.find(B, Graveyard, BELL).is_some());
}

#[test]
fn cr_601_2a_an_exchange_changes_the_affected_set_but_preserves_the_caster() {
    let (mut sc, bell) = scene();
    sc.card(B, Battlefield, "Test Ash Fox");
    let other = sc.card(C, Battlefield, BELL);
    let mut s = Script::new(sc.build());
    s.cast(OATH)
        .pass_all()
        .pick("exchange", |_, o| matches!(o, OptionDesc::Accept))
        .pass_all();
    assert_eq!(grants(&s, bell), 0);
    assert_eq!(grants(&s, other), 1);
    s.pass().pass().activate(BELL).target_player(B).pass_all();
    assert!(s.st.stack.is_empty());
    s.pass()
        .pass()
        .activate(BELL)
        .target_player(A)
        .pass_all()
        .pass_all();
    assert!(s.find(C, Graveyard, BELL).is_some());
    assert_eq!(s.st.player(C).life, 37);
}

#[test]
fn cr_608_2c_an_unsuccessful_sacrifice_still_costs_the_trigger_controller_life() {
    let (mut sc, bell) = scene();
    sc.card(A, Hand, "Test Ash Loan");
    let mut s = Script::new(sc.build());
    s.cast(OATH)
        .pass_all()
        .pass()
        .activate(BELL)
        .target_player(A)
        .pass_all();
    s.cast("Test Ash Loan")
        .target_object(bell)
        .pass_all()
        .pass_all();
    assert_eq!(controller_of(&s.st, bell), A);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(A).life, 39);
}

#[test]
fn cr_800_4a_remaining_players_trigger_resolves_after_lethal_damage_to_the_caster() {
    let (mut sc, _) = scene();
    sc.life(A, 1);
    sc.turn(B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass().pass().cast(OATH).pass_all();
    s.activate(BELL).target_player(A).pass_all();
    assert_eq!(s.st.players_in_game(), 2);
    s.pass_all();
    assert!(s.find(B, Graveyard, BELL).is_some());
    assert_eq!(s.st.player(B).life, 37);
}

#[test]
fn reject_inexact_caster_sets_trigger_constraints_and_loss_recipients() {
    for bad in [
        GRANT.replace("Caster & Valid", "You & Valid"),
        GRANT.replace("Permanent.OppCtrl", "Creature.OppCtrl"),
        GRANT.replace("Permanent.IsRemembered", "Permanent"),
        GRANT.replace("Card.Self", "Card"),
        GRANT.replace("OriginalHostRemembered", "You"),
        GRANT.replace("Execute$ Pay", "Execute$ Pay | CombatDamage$ True"),
        GRANT.replace("DB$ Sacrifice", "DB$ Sacrifice | Optional$ True"),
        GRANT.replace("TriggeredSourceController", "Opponent"),
        GRANT.replace("LifeAmount$ 3", "LifeAmount$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
