//! D-2182. See docs/rules-notes/d2182-graveyard-spell-payment.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Blue, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ink Moth";
const SPELL: &str = "Name:Test Ink Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fee | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Fee:AB$ ImmediateTrigger | Cost$ X | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ Play | TgtZone$ Graveyard | WithoutManaCost$ True | ValidSA$ Spell | ValidTgts$ Instant.cmcEQX,Sorcery.cmcEQX | Optional$ True | ReplaceGraveyard$ Exile\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const LIFE: &str = "Name:Test Ink Mix\nManaCost:U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ZERO: &str = "Name:Test Ink Pool\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Ink Eraser\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn start() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, LIFE, ZERO, REMOVE], &[]),
        2182,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &[NAME, "Test Ink Eraser"]);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.card(B, Graveyard, "Test Ink Mix");
    sc.cards(A, Graveyard, &["Test Ink Pool", NAME]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("pay {X}. When you do") && text.contains("with mana value X"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s
}
fn pay(s: &mut Script, x: u32) {
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    s.respond(Response::Number(x));
    for _ in 0..x {
        s.tap("Island", Blue);
    }
}
#[test]
fn cr_603_12_payment_precedes_target_and_cast_is_optional() {
    for (x, owner, name) in [(0, A, "Test Ink Pool"), (1, B, "Test Ink Mix")] {
        let mut s = start();
        let card = s.find(owner, Graveyard, name).unwrap();
        pay(&mut s, x);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(card)
            }]
        );
        let mut decline = Script::new(load_json(&save_json(&s.st)).unwrap());
        decline
            .target_object(card)
            .pass_all()
            .respond(Response::Pick(vec![]));
        assert!(decline.st.objects.contains_key(&card));
        s.target_object(card).pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        s.pick("cast", |_, o| *o == OptionDesc::Card { card });
        assert_eq!(s.st.stack[0].controller, A);
        s.pass_all();
        assert!(s.find(owner, Exile, name).is_some());
        assert_eq!(s.st.player(A).life, 41 + x as i32);
    }
}
#[test]
fn cr_118_5_declining_never_targets_and_a_payment_can_have_no_legal_target() {
    let mut s = start();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.st.stack.is_empty());
    let mut s = start();
    pay(&mut s, 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).tapped)
            .count(),
        2
    );
}
#[test]
fn cr_608_2b_a_departed_target_is_not_cast() {
    let mut s = start();
    let id = s.find(B, Graveyard, "Test Ink Mix").unwrap();
    pay(&mut s, 1);
    s.target_object(id);
    s.cast("Test Ink Eraser")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn inconsistent_choices_and_unbound_payments_remain_blocked() {
    for (a, b) in [
        ("Count$xPaid", "Count$YourLifeTotal"),
        ("Sorcery.cmcEQX", "Sorcery"),
        ("Cost$ X", "Cost$ X X"),
        ("Optional$ True", "Optional$ False"),
        ("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}
