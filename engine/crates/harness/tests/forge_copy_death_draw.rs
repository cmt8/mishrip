//! D-840. Activated temporary copies. Invented scripts only.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Fox";
const FOX: &str = "Name:Test Glass Fox\nManaCost:2 R\nTypes:Creature Fox\nPT:3/2\n\
A:AB$ CopyPermanent | Cost$ R T Discard<1/Card> | ValidTgts$ Creature.Other+YouCtrl | PumpKeywords$ Haste | RememberTokens$ True | AtEOT$ Sacrifice | SorcerySpeed$ True | SubAbility$ Mark | SpellDescription$ Text.\n\
SVar:Mark:DB$ Animate | Defined$ Remembered | Triggers$ End | SubAbility$ Clear\n\
SVar:End:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Replace\n\
SVar:Replace:DB$ Draw\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
K:Blitz:1 R\nOracle:Create a token that copies another target creature you control. Activate only as a sorcery.";
const FINCH: &str =
    "Name:Test Glass Finch\nManaCost:1 W\nTypes:Creature Bird\nPT:1/2\nK:Flying\nOracle:Flying";
const DOUBLE: &str = "Name:Test Glass Twin\nManaCost:1 G\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const KILL: &str = "Name:Test Glass Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Glass Repeat\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Glass Tame\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FOX, FINCH, DOUBLE, KILL, COPY, STEAL], &[]),
        840,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Test Glass Finch");
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Island");
    sc
}

fn activate(s: &mut Script) {
    let fox = s.find(A, Battlefield, NAME).unwrap();
    let bird = s.find(A, Battlefield, "Test Glass Finch").unwrap();
    s.activate(NAME);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(bird)
        }]
    );
    s.target_object(bird).pay();
    s.pick(
        "discard",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Island"),
    )
    .pay();
    assert!(s.st.object(fox).tapped);
    assert!(s.find(A, Graveyard, "Island").is_some());
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn grants_and_sacrifice_track_each_actual_copy_even_when_the_source_dies() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Glass Twin");
    sc.card(B, Hand, "Test Glass Break");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap()))[0].clone();
    for phrase in [
        "another target creature you control",
        "that token gains haste",
        "dies",
        "draw a card",
        "next end step",
        "sorcery",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    activate(&mut s);
    s.pass()
        .cast("Test Glass Break")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s).len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    for id in tokens(&s) {
        assert!(chars(&s.st, id).has(Keyword::Haste));
        assert!(chars(&s.st, id).has(Keyword::Flying));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(tokens(g).is_empty());
        if g.kind() == ChoiceKind::OrderTriggers {
            g.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    }
    assert_eq!(&s.events[mark..], &saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_further_copy_has_neither_grant_nor_delayed_sacrifice() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Glass Repeat", "Test Glass Break"]);
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass_all();
    let first = tokens(&s)[0];
    s.cast("Test Glass Repeat").target_object(first).pass_all();
    let next = tokens(&s).into_iter().find(|&id| id != first).unwrap();
    assert!(chars(&s.st, next).has(Keyword::Flying));
    assert!(!chars(&s.st, next).has(Keyword::Haste));
    s.pass_all().pass_all().pass_all();
    assert_eq!(tokens(&s), vec![next]);
    s.cast("Test Glass Break").target_object(next).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}

#[test]
fn control_change_prevents_sacrifice_and_redirects_the_draw() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Glass Break");
    sc.card(B, Hand, "Test Glass Tame");
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass_all();
    let id = tokens(&s)[0];
    s.pass()
        .cast("Test Glass Tame")
        .target_object(id)
        .pass_all();
    s.pass_all().pass_all();
    assert!(s.st.still_there(id));
    s.cast("Test Glass Break")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 0);
}

#[test]
fn only_as_a_sorcery_and_only_for_a_still_legal_target() {
    let mut sc = scene();
    sc.turn(A, Step::End);
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let mut sc = scene();
    sc.card(B, Hand, "Test Glass Tame");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Glass Finch").unwrap();
    activate(&mut s);
    s.pass()
        .cast("Test Glass Tame")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(tokens(&s).is_empty());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn unknown_grants_durations_and_memory_are_blocked() {
    for bad in [
        FOX.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
        FOX.replace("Card.Self", "Creature.YouCtrl"),
        FOX.replace("Triggers$ End", "Triggers$ End | Duration$ UntilEndOfTurn"),
        FOX.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        FOX.replace("Defined$ Remembered", "Defined$ Targeted"),
        FOX.replace("AtEOT$ Sacrifice", "AtEOT$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
