//! D-474. See docs/rules-notes/d474-paid-graveyard-cast.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    mana::ManaType::Green, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const THIEF:&str="Name:Test Borrower
ManaCost:1
Types:Creature Rogue
PT:1/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.
SVar:Lift:DB$ Play | ValidTgts$ Permanent.nonLand+ControlledBy TriggeredTarget | TgtZone$ Graveyard | ValidSA$ Spell | Optional$ True | ManaConversion$ AnyType->AnyType
Oracle:Text.";
const HIT: &str = "Name:Test Copper Hound
ManaCost:R
Types:Creature Dog
PT:2/1
Oracle:";
const NOTE: &str = "Name:Test Red Note
ManaCost:R
Types:Instant
A:SP$ GainLife | LifeAmount$ 2
Oracle:Text.";
const VOID: &str = "Name:Test Void
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Card | TgtZone$ Graveyard | Origin$ Graveyard | Destination$ Exile
Oracle:Text.";
const GOOD: &str = "Test Copper Hound";
fn hit(mana: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[THIEF, HIT, NOTE, VOID], &[]),
        474,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let rogue = sc.card(A, Battlefield, "Test Borrower");
    sc.card(A, Hand, "Test Red Note");
    sc.card(A, Hand, "Test Void");
    if mana {
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
    }
    // Other players also have a valid permanent. Only C was dealt damage.
    sc.card(A, Graveyard, GOOD);
    sc.card(B, Graveyard, GOOD);
    sc.cards(C, Graveyard, &["Forest", "Test Red Note"]);
    let id = sc.card(C, Graveyard, GOOD);
    let mut s = Script::new(sc.build());
    let rules = card_model::describe::rules_text(s.st.card_def(rogue)).join(" ");
    assert!(
        rules.contains("that player's graveyard") && rules.contains("mana of any type"),
        "{rules}"
    );
    s.pass_all().pick("attack C", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    for _ in 0..10 {
        match s.kind() {
            ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass_all();
            }
            ChoiceKind::ChooseTargets { .. } => break,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(s.who(), A);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(id)
        }]
    );
    (s, id)
}

#[test]
fn only_the_damaged_players_card_is_an_option_and_payment_is_for_this_cast() {
    let (mut s, id) = hit(true);
    s.target_object(id).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0])).pay();
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].controller, A);
        assert!(
            g.events
                .iter()
                .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Green]))
        );
        g.pass_all();
        let dog =
            g.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&o| g.name(o) == GOOD)
                .unwrap();
        assert_eq!(g.st.object(dog).owner, C);
        assert_eq!(controller_of(&g.st, dog), A);
        // The other Forest cannot pay the ordinary red spell.
        assert!(!g.can_cast("Test Red Note"));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn choosing_the_target_does_not_commit_to_casting_it_or_removing_it() {
    let (mut s, id) = hit(true);
    s.target_object(id)
        .pass_all()
        .respond(Response::Pick(vec![]));
    assert_eq!(s.st.object(id).zone, Graveyard);
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast("Test Red Note"));
}
#[test]
fn a_target_is_required_even_if_no_cast_can_be_paid_for() {
    let (mut s, id) = hit(false);
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    s.target_object(id).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(id).zone, Graveyard);
}
#[test]
fn removing_the_target_in_response_cannot_substitute_another_players_copy() {
    let (mut s, id) = hit(true);
    s.target_object(id)
        .cast("Test Void")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(!s.st.objects.contains_key(&id));
    assert_eq!(s.st.zones.exile.len(), 1);
    for p in [A, B] {
        assert!(s.find(p, Graveyard, GOOD).is_some());
    }
}
#[test]
fn reject_unsupported_graveyards_permissions_and_riders() {
    for (a, b) in [
        ("AnyType->AnyType", "AnyType->AnyColor"),
        ("TriggeredTarget", "You"),
        ("Permanent.nonLand", "Card"),
        ("Graveyard", "Hand"),
        ("Optional$ True", "Optional$ False"),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("ValidSA$ Spell", "ValidSA$ Spell | WithoutManaCost$ True"),
    ] {
        assert!(!forge_test_blockers(&THIEF.replace(a, b)).is_empty(), "{b}");
    }
}
