//! D-972. CR 400.7, 603.4 and 611.2a. See docs/rules-notes/d972-exiled-graveyards.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of,
    mana::ManaType::Green, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const NAME: &str = "Test Echo Gate";
const SPELL: &str = "Name:Test Echo Gate\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | Defined$ Player.Opponent | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Open | RememberObjects$ Remembered | ForgetOnMoved$ Exile | Duration$ Permanent | SubAbility$ Wait\n\
 SVar:Open:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.nonLand+IsRemembered | MayPlayIgnoreType$ True | MayPlay$ True | Description$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | PresentZone$ Exile | IsPresent$ Card.IsTriggerRemembered | RememberObjects$ RememberedLKI | Execute$ Put | SubAbility$ Depart\n\
 SVar:Put:DB$ ChangeZone | Origin$ Exile | Destination$ Graveyard | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Depart:DB$ ChangeZone | Defined$ Self | Origin$ Stack | Destination$ Exile\nOracle:Exile your opponents' graveyards. You may cast spells from among those cards this turn using mana as though it were mana of any type. Put the rest back at the next end step. Exile this spell.";
const TOWER: &str = "Name:Test Echo Tower\nManaCost:C U\nTypes:Artifact\nOracle:";
const SPARK: &str = "Name:Test Echo Spark\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Echo Rock\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const KEY: &str = "Test Echo Tower";
const QUICK: &str = "Test Echo Spark";

fn scene(when: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, TOWER, SPARK, ROCK], &[]),
        972,
    );
    sc.turn(A, when);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn separate_players_exile_together_cast_with_real_payment_and_return_to_owners() {
    let mut sc = scene(Step::PostcombatMain);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let mine = sc.card(A, Graveyard, KEY);
    let other = sc.card(B, Exile, KEY);
    sc.cards(B, Graveyard, &[KEY, "Island"]);
    sc.cards(C, Graveyard, &[QUICK, "Swamp", "Plains"]);
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("cast those cards")
            && text.contains("this turn")
            && text.contains("remain exiled")
            && text.contains("their owners' graveyards"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 7);
    assert_eq!(s.find(A, Graveyard, KEY), Some(mine));
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.delayed[0].objects.len(), 5);
    assert_eq!(s.st.delayed[0].objects, s.st.lasting[0].objects);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==other)));
    s.cast(KEY).tap("Forest", Green).tap("Forest", Green).pay();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green,Green]))
    );
    s.pass_all();
    let id = s.find(B, Battlefield, KEY).unwrap();
    assert_eq!(controller_of(&s.st, id), A);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast(QUICK).pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    assert_eq!(s.who(), C);
    s.respond(Response::Order(vec![1, 0]));
    for (p, name) in [(B, "Island"), (C, "Swamp"), (C, "Plains"), (C, QUICK)] {
        assert!(s.find(p, Graveyard, name).is_some());
    }
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.zones.exile.contains(&other));
}

#[test]
fn after_the_last_card_leaves_the_delayed_trigger_does_nothing() {
    for in_response in [true, false] {
        let mut sc = scene(Step::PostcombatMain);
        sc.card(B, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        let old = s.find(B, Exile, NAME).unwrap();
        if in_response {
            s.pass_all();
            assert_eq!(s.st.stack.len(), 1);
        }
        s.cast(NAME).pay().pass_all();
        let new = s.find(B, Exile, NAME).unwrap();
        assert_ne!(old, new);
        assert!(!s.can_cast(NAME));
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.exile.contains(&new));
    }
}

#[test]
fn post_end_step_cast_permission_expires_before_the_delayed_return() {
    let mut sc = scene(Step::End);
    sc.cards(B, Graveyard, &[QUICK, KEY]);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(s.can_cast(QUICK));
    assert!(!s.can_cast(KEY));
    for _ in 0..24 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.find(B, Exile, QUICK).is_some());
    assert!(!s.can_cast(QUICK));
}

#[test]
fn payment_restrictions_still_apply() {
    let mut sc = scene(Step::PostcombatMain);
    sc.card(C, Graveyard, KEY);
    sc.cards(A, Battlefield, &["Test Echo Rock", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(!s.can_cast(KEY));
}

#[test]
fn reject_mismatched_timing_grants_trackers_and_destinations() {
    for (old, new) in [
        ("Defined$ Player.Opponent", "Defined$ You"),
        ("MayPlayIgnoreType$ True", "MayPlayIgnoreColor$ True"),
        ("Card.nonLand+IsRemembered", "Card.IsRemembered"),
        ("PresentZone$ Exile", "PresentZone$ Graveyard"),
        ("Defined$ DelayTriggerRememberedLKI", "Defined$ Self"),
        ("Origin$ Stack", "Origin$ Command"),
        ("this turn", "until next turn"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
