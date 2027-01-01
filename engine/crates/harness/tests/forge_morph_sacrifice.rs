//! D-2421. CR 116.2b, 303.4k, 702.37e, 704.5m, 708.11.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moon Veil";
const VEIL: &str = "Name:Test Moon Veil\nManaCost:1 B\nTypes:Enchantment Aura\n\
 K:Enchant:Creature\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Deathtouch & Indestructible | Description$ Text.\n\
 K:Morph:Sac<1/Creature.Other/another creature>\n\
 R:Event$ TurnFaceUp | ValidCard$ Card.Self | ReplaceWith$ Join | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Join:DB$ Attach | Choices$ Creature | ChoiceTitle$ Choose | Object$ Self | Optional$ True\nOracle:Text.";
const FOX: &str = "Name:Test Sky Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SHY: &str =
    "Name:Test Shy Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Text.";
const SAFE: &str = "Name:Test Safe Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Protection from black\nOracle:Text.";
const LIGHT: &str = "Name:Test Dawn Light\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Creature.faceDown | SpellDescription$ Text.\nOracle:Text.";
const CREATURE: &str = "Name:Test Sky Mole\nManaCost:3\nTypes:Creature Mole\nPT:4/4\nK:Morph:Sac<2/Mountain>\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VEIL, FOX, SHY, SAFE, LIGHT, CREATURE], &[]),
        2421,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Island", "Island", "Island"]);
    sc
}
fn cast(s: &mut Script) -> ObjectId {
    s.pick("cast face down", |_, o| {
        matches!(o, OptionDesc::CastFaceDown { .. })
    })
    .pay()
    .pass_all();
    let object = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).face_down.is_some())
        .unwrap();
    assert_eq!(chars(&s.st, object).power, Some(2));
    object
}
fn pay(s: &mut Script, object: ObjectId) {
    s.pick(
        "turn face up",
        |_, o| matches!(o,OptionDesc::MorphSacrifice{object:id,..} if *id==object),
    );
}
fn card(s: &mut Script, id: ObjectId) {
    s.pick(
        "choose a card",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}

#[test]
fn pay_before_attaching_without_targeting_and_without_priority() {
    let mut sc = scene();
    let hand = sc.card(A, Hand, NAME);
    let first = sc.card(A, Battlefield, "Test Sky Fox");
    let second = sc.card(A, Battlefield, "Test Sky Fox");
    let shy = sc.card(B, Battlefield, "Test Shy Fox");
    sc.card(B, Battlefield, "Test Safe Fox");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(hand)).join(" ");
    assert!(
        words.contains("Sacrifice another creature") && words.contains("attach it to a creature"),
        "{words}"
    );
    let aura = cast(&mut s);
    pay(&mut s, aura);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: first },
            OptionDesc::Card { card: second }
        ]
    );
    assert!(s.st.object(aura).face_down.is_some());
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::MorphSacrifice{object,..} if *object==aura))
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    card(&mut s, first);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::AuraHost, A));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: second },
            OptionDesc::Card { card: shy }
        ]
    );
    assert!(s.st.stack.is_empty());
    s.st = load_json(&save_json(&s.st)).unwrap();
    card(&mut s, shy);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Priority, A));
    assert_eq!(s.st.object(aura).attached_to, Some(shy));
    assert!(chars(&s.st, shy).has(Keyword::Indestructible));
    assert!(chars(&s.st, shy).has(Keyword::Deathtouch));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::MorphSacrifice { .. })));
}
#[test]
fn an_aura_with_no_host_goes_to_its_owners_graveyard() {
    for may_choose in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        let first = sc.card(A, Battlefield, "Test Sky Fox");
        if may_choose {
            sc.card(B, Battlefield, "Test Shy Fox");
        }
        let mut s = Script::new(sc.build());
        let aura = cast(&mut s);
        pay(&mut s, aura);
        if s.kind() == ChoiceKind::Sacrifice {
            card(&mut s, first);
        }
        if may_choose {
            assert_eq!(s.kind(), ChoiceKind::AuraHost);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn another_effect_can_turn_it_up_even_when_the_cost_cannot_be_paid() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Dawn Light");
    let host = sc.card(B, Battlefield, "Test Sky Fox");
    let mut s = Script::new(sc.build());
    let aura = cast(&mut s);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::MorphSacrifice { .. })));
    s.pass()
        .cast("Test Dawn Light")
        .pick(
            "face down",
            |_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==aura),
        )
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::AuraHost, A));
    card(&mut s, host);
    assert_eq!(s.st.object(aura).attached_to, Some(host));
    assert!(s.find(B, Graveyard, "Test Dawn Light").is_some());
}
#[test]
fn a_fixed_count_sacrifice_checks_resources_on_the_battlefield() {
    for n in [1, 2] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Sky Mole");
        for _ in 0..n {
            sc.card(A, Battlefield, "Mountain");
        }
        let mut s = Script::new(sc.build());
        let mole = cast(&mut s);
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::MorphSacrifice { .. })),
            n == 2
        );
        if n == 2 {
            pay(&mut s, mole);
            if s.kind() == ChoiceKind::Sacrifice {
                s.respond(Response::Pick(vec![0, 1]));
            }
            s.keep_graveyard_order();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(chars(&s.st, mole).power, Some(4));
            assert_eq!(s.st.zones.graveyards[0].len(), 2);
        }
    }
}
#[test]
fn unsupported_costs_and_attachment_instructions_stay_blocked() {
    for bad in [
        VEIL.replace("Sac<1/", "Sac<0/"),
        VEIL.replace("Sac<1/", "Sac<X/"),
        VEIL.replace(
            "Sac<1/Creature.Other/another creature>",
            "Sac<1/Creature.Other> PayLife<2>",
        ),
        VEIL.replace("Optional$ True", "Optional$ False"),
        VEIL.replace("Choices$ Creature", "Choices$ Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn normal_casting_still_requires_a_legal_target() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Swamp");
    let host = sc.card(B, Battlefield, "Test Sky Fox");
    sc.card(B, Battlefield, "Test Shy Fox");
    sc.card(B, Battlefield, "Test Safe Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(host)
        }]
    );
    s.target("Test Sky Fox").pay().pass_all();
    let aura = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(host));
    assert!(chars(&s.st, host).has(Keyword::Deathtouch));
}
