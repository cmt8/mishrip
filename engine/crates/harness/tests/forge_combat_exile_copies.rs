//! D-1652. Two different sets of creatures, one exiled card.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Radiant Trail";
const GIFT: &str = "Test Amber Wave";
const CAT: &str = "Test Swift Kit";
const TRAIL: &str = "Name:Test Radiant Trail\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | RememberChanged$ True | SubAbility$ Strong | SpellDescription$ Text.\n\
 SVar:Strong:DB$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +Bonus | SubAbility$ Watch\nSVar:Bonus:Remembered$CardManaCost\n\
 SVar:Watch:DB$ Effect | Triggers$ Battle | RememberObjects$ Remembered | SubAbility$ Clear\n\
 SVar:Battle:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Offer | TriggerDescription$ Text.\n\
 SVar:Offer:DB$ Play | CopyCard$ True | Defined$ Remembered | WithoutManaCost$ True | ValidSA$ Spell | Amount$ All | Optional$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target instant or sorcery card from your graveyard. Your creatures get a bonus. Your combat damage may cast a copy.";
const WAVE: &str = "Name:Test Amber Wave\nManaCost:2 U\nTypes:Kindred Instant Eldrazi\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const RUN: &str =
    "Name:Test Swift Kit\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nK:Haste\nOracle:Haste";
const CALL: &str = "Name:Test Amber Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Sideboard,Exile | Destination$ Hand | ChangeType$ Card.Eldrazi+YouOwn | ChangeNum$ 1 | Hidden$ True | Reveal$ True | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Amber Fade\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAIL, WAVE, RUN, CALL, REMOVE], &[]),
        1652,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let first = sc.card(A, Battlefield, CAT);
    let target = sc.card(A, Graveyard, GIFT);
    sc.card(B, Graveyard, GIFT);
    sc.cards(A, Hand, &[NAME, CAT, "Test Amber Call", "Test Amber Fade"]);
    sc.turn(A, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("this turn, copy the exiled card")
            && words.contains("that card's mana value"),
        "{words}"
    );
    s.cast(NAME);
    assert_eq!(s.options().len(), 1);
    s.target_object(target);
    (s, first, target)
}
fn hit(s: &mut Script, n: usize) {
    s.pass_all().pass_all();
    for _ in 0..n {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    assert_eq!(s.st.turn.step, Step::DeclareAttackers);
    s.pass_all().pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..n).collect()));
    }
    assert_eq!(s.st.stack.len(), n);
}
#[test]
fn cr_611_2c_bonus_only_for_original_creatures_but_every_attacker_can_trigger() {
    let (mut s, first, _) = scene();
    s.pass_all();
    let exile = s.find(A, Exile, GIFT).unwrap();
    assert_eq!(chars(&s.st, first).power, Some(4));
    s.cast(CAT).pay().pass_all();
    let next = *s.st.zones.battlefield.last().unwrap();
    assert_ne!(first, next);
    assert_eq!(chars(&s.st, next).power, Some(1));
    hit(&mut s, 2);
    assert_eq!(s.st.player(B).life, 35);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.respond(Response::Pick(vec![])).pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(g.st.player(A).life, 45);
        assert_eq!(g.find(A, Exile, GIFT), Some(exile));
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::CopiedInExile{original,..} if *original==exile)),
        2
    );
    for _ in 0..8 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.delayed.is_empty());
    assert_eq!(chars(&s.st, first).power, Some(1));
}

#[test]
fn cr_603_7c_returning_the_card_to_hand_in_response_prevents_a_copy() {
    let (mut s, first, _) = scene();
    s.pass_all();
    hit(&mut s, 1);
    s.cast("Test Amber Call").pay().pass_all();
    if s.kind() == ChoiceKind::ChooseCards {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(A, Hand, GIFT).is_some());
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
    assert_eq!(chars(&s.st, first).power, Some(4));
    assert!(s.st.stack.is_empty());
}

#[test]
fn an_illegal_target_prevents_both_parts_of_the_spell() {
    let (mut s, first, target) = scene();
    s.cast("Test Amber Fade")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, first).power, Some(1));
    assert!(s.st.delayed.is_empty());
}
#[test]
fn reject_noncombat_mandatory_or_unrelated_delayed_sequences() {
    assert!(
        forge_test_blockers(TRAIL).is_empty(),
        "{:?}",
        forge_test_blockers(TRAIL)
    );
    for (old, new) in [
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("Optional$ True", "Optional$ False"),
        (" | Optional$ True", ""),
        ("Remembered$CardManaCost", "Remembered$CardPower"),
        ("Amount$ All", "Amount$ 3"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&TRAIL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
