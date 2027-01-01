//! D-2290. See docs/rules-notes/d2290-next-combat-return.md.
use card_model::{Keyword, describe::rules_text};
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
const NAME: &str = "Test Valley Gate";
const FOX: &str = "Test Valley Fox";
const LYNX: &str = "Test Valley Lynx";
const GATE: &str = "Name:Test Valley Gate\nManaCost:R\nTypes:Enchantment\n\
A:AB$ ChangeZoneAll | Cost$ Exile<1/CARDNAME> | ChangeType$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait | SpellDescription$ Text.\n\
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ Player | RememberObjects$ RememberedLKI | Execute$ Back | SubAbility$ Done\n\
SVar:Back:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Battlefield | ChangeType$ Card.IsTriggerRemembered | RememberChanged$ True | SubAbility$ Speed\n\
SVar:Speed:DB$ PumpAll | KW$ Haste | ValidCards$ Card.IsRemembered | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const ANIMAL: &str = "Name:Test Valley Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const FLASH: &str = "Name:Test Valley Lynx\nManaCost:0\nTypes:Legendary Creature Cat\nPT:1/2\nK:Flash\nOracle:Flash";
const TAKE: &str = "Name:Test Valley Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Valley Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Valley Echo\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card,Emblem | TargetType$ Activated.YouCtrl | SpellDescription$ Text.\nOracle:Copy target activated ability you control.";
const STOP: &str = "Name:Test Valley Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn scene(step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, ANIMAL, FLASH, TAKE, MIRROR, COPY, STOP], &[]),
        2290,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}

fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.active == p && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("missed {step:?}");
}

#[test]
fn actual_entrants_return_to_their_owners_with_haste() {
    let (mut sc, gate) = scene(Step::PrecombatMain);
    let ours = sc.card(A, Battlefield, FOX);
    let theirs = sc.card(B, Battlefield, LYNX);
    sc.card(A, Hand, "Test Valley Loan");
    let old = sc.card(A, Exile, FOX);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        text.contains("beginning of the next combat")
            && text
                .contains("their owners' control. Those permanents gain haste until end of turn"),
        "{text}"
    );
    s.cast("Test Valley Loan")
        .target_object(theirs)
        .pass_all()
        .activate(NAME)
        .pay();
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.object(ours).zone, Battlefield);
    s.pass_all();
    assert_eq!(s.st.delayed[0].objects.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        advance(game, A, Step::BeginningOfCombat);
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        let fox = game.find(A, Battlefield, FOX).unwrap();
        let lynx = game.find(B, Battlefield, LYNX).unwrap();
        assert_eq!(game.st.object(old).zone, Exile);
        assert_ne!(fox, ours);
        assert_ne!(lynx, theirs);
        for (id, owner) in [(fox, A), (lynx, B)] {
            assert_eq!(controller_of(&game.st, id), owner);
            assert!(chars(&game.st, id).has(Keyword::Haste));
        }
        game.pass_all();
        assert!(game.options().contains(&OptionDesc::Attack {
            attacker: fox,
            defender: B
        }));
        advance(game, B, Step::Upkeep);
        assert!(!chars(&game.st, fox).has(Keyword::Haste));
        assert!(!chars(&game.st, lynx).has(Keyword::Haste));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_past_beginning_waits_for_the_opponents_combat() {
    let (mut sc, _) = scene(Step::BeginningOfCombat);
    sc.card(A, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    advance(&mut s, A, Step::PostcombatMain);
    assert!(s.find(A, Exile, FOX).is_some());
    advance(&mut s, B, Step::BeginningOfCombat);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert!(s.find(A, Battlefield, FOX).is_some());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn departed_commander_and_token_stay_away() {
    let (mut sc, _) = scene(Step::PrecombatMain);
    let fox = sc.card(A, Battlefield, FOX);
    sc.commander(A, Battlefield, LYNX);
    sc.card(A, Hand, "Test Valley Twin");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Twin").target_object(fox).pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 4);
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    advance(&mut s, A, Step::BeginningOfCombat);
    s.pass_all();
    assert!(s.find(A, Command, LYNX).is_some());
    assert_eq!(s.st.zones.battlefield.len(), 1);
    let back = s.find(A, Battlefield, FOX).unwrap();
    assert!(chars(&s.st, back).has(Keyword::Haste));
}

#[test]
fn countering_the_one_shot_trigger_leaves_the_cards_exiled() {
    let (mut sc, _) = scene(Step::PrecombatMain);
    sc.card(A, Battlefield, FOX);
    sc.card(B, Hand, "Test Valley Stop");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    advance(&mut s, A, Step::BeginningOfCombat);
    let trigger = s.st.stack[0].id;
    s.pass()
        .cast("Test Valley Stop")
        .target_object(trigger)
        .pass_all();
    assert!(s.st.stack.is_empty());
    advance(&mut s, B, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, FOX).is_some());
}

#[test]
fn copy_and_original_exile_different_groups_on_resolution() {
    let (mut sc, _) = scene(Step::PrecombatMain);
    sc.card(A, Battlefield, FOX);
    sc.card(A, Hand, LYNX);
    sc.card(A, Battlefield, "Test Valley Echo");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    let ability = s.st.stack[0].id;
    s.activate("Test Valley Echo")
        .target_object(ability)
        .pay()
        .pass_all()
        .pass_all();
    let exiled = s.find(A, Exile, FOX).unwrap();
    assert_eq!(s.st.delayed[0].objects, [exiled]);
    s.cast(LYNX).pass_all().pass_all();
    let second = s.find(A, Exile, LYNX).unwrap();
    assert_eq!(s.st.delayed[1].objects, [second]);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
    s.pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 3);
    for name in [FOX, LYNX] {
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(chars(&s.st, id).has(Keyword::Haste));
    }
}

#[test]
fn reject_unsupported_group_link_or_duration() {
    assert!(forge_test_blockers(GATE).is_empty());
    for (was, now) in [
        ("Card.IsTriggerRemembered", "Card"),
        ("Card.IsRemembered", "Creature.YouCtrl"),
        ("KW$ Haste", "KW$ Haste | Duration$ Permanent"),
        ("KW$ Haste", "KW$ Haste & Flying"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Origin$ Exile", "Origin$ Graveyard"),
        (
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
        (
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&GATE.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
