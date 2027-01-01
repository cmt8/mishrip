//! D-1234. Invented scripts. See docs/rules-notes/d1234-graveyard-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    layers::chars,
    player_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Choir";
const CHOIR: &str = "Name:Test Glass Choir\nManaCost:1\nTypes:Sorcery\nK:Delve\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True | StaticEffect$ Ghost | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | SpellDescription$ Text.\n\
 SVar:Seats:PlayerCountPlayers$Amount\nSVar:Ghost:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Spirit\n\
 Oracle:For each player, choose up to one target creature card in that player's graveyard. Put those cards onto the battlefield under your control. They are also Spirits.";
const CAT: &str = "Name:Test Glass Cat\nManaCost:W\nTypes:Creature Cat\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Glass Fox\nManaCost:R\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Glass Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/2\nOracle:";
const CRYPT: &str = "Name:Test Glass Shrine\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Moved | ValidCard$ Creature.Spirit | Destination$ Battlefield | ReplaceWith$ Rest | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Rest:DB$ Tap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
const REMOVE: &str = "Name:Test Glass Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VEIL: &str = "Name:Test Glass Veil\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CHOIR, CAT, FOX, BIRD, CRYPT, REMOVE, VEIL], &[]),
        1234,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Glass Wind"]);
    sc.card(A, Battlefield, "Test Glass Shrine");
    sc.card(B, Battlefield, "Test Glass Veil");
    sc
}

#[test]
fn choose_at_most_one_target_from_each_graveyard_including_yours() {
    let mut sc = setup();
    let cat = sc.card(A, Graveyard, "Test Glass Cat");
    let spare = sc.card(A, Graveyard, "Forest");
    let fox = sc.card(B, Graveyard, "Test Glass Fox");
    let bird = sc.card(B, Graveyard, "Test Glass Bird");
    let last = sc.card(C, Graveyard, "Test Glass Bird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to one target creature card in that player's graveyard")
            && text.contains("also Spirits"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(cat)
        }]
    );
    s.target_object(cat);
    assert_eq!(
        s.options(),
        [fox, bird].map(|id| OptionDesc::Target {
            target: Target::Object(id)
        })
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut copy] {
        g.target_object(fox).target_object(last).pay();
        assert_eq!(g.kind(), ChoiceKind::Delve);
        g.pick("delve", |_, o| *o == OptionDesc::Card { card: spare });
        assert_eq!(
            player_view(&g.st, C).stack[0].targets,
            [cat, fox, last].map(Target::Object)
        );
        g.cast("Test Glass Wind")
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert!(g.find(B, Exile, "Test Glass Fox").is_some());
        assert_eq!(g.find(B, Graveyard, "Test Glass Bird"), Some(bird));
        for (owner, name, kind) in [(A, "Test Glass Cat", "Cat"), (C, "Test Glass Bird", "Bird")] {
            let id = g.find(owner, Battlefield, name).unwrap();
            let c = chars(&g.st, id);
            assert_eq!(c.controller, A);
            assert_eq!(g.st.object(id).owner, owner);
            assert!(c.has_subtype(kind) && c.has_subtype("Spirit"));
            assert!(g.st.object(id).tapped);
        }
    }
    assert_eq!(&s.events[n..], copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn delve_can_exile_your_chosen_target_after_all_target_choices() {
    let mut sc = setup();
    let cat = sc.card(A, Graveyard, "Test Glass Cat");
    sc.card(B, Graveyard, "Test Glass Fox");
    let bird = sc.card(C, Graveyard, "Test Glass Bird");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(cat)
        .respond(Response::Pick(vec![]))
        .target_object(bird)
        .pay();
    assert_eq!(s.kind(), ChoiceKind::Delve);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Exile, "Test Glass Cat").is_some());
    assert!(s.find(B, Graveyard, "Test Glass Fox").is_some());
    assert!(s.find(C, Battlefield, "Test Glass Bird").is_some());
}

#[test]
fn an_empty_selection_is_legal() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .respond(Response::Pick(vec![0]))
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
}

#[test]
fn unrelated_variable_targets_and_modifiers_stay_blocked() {
    for bad in [
        CHOIR.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        CHOIR.replace("ValidTgts$ Creature", "ValidTgts$ Artifact"),
        CHOIR.replace("TargetMin$ 0", "TargetMin$ 1"),
        CHOIR.replace("GainControl$ True", "GainControl$ False"),
        CHOIR.replace("AddType$ Spirit", "AddType$ Artifact"),
        CHOIR.replace("AddType$ Spirit", "AddType$ Spirit | AddColor$ Black"),
        CHOIR.replace("PlayerCountPlayers", "PlayerCountOpponents"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
