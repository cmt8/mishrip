//! D-2347. Suspect the actual token batch and check the entire battlefield.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, mana::ManaType::Black, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CASE:&str="Name:Test Dusty Mystery
ManaCost:0
Types:Enchantment Case
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fox | TriggerDescription$ Text.
SVar:Fox:DB$ Token | TokenScript$ test_dust | RememberTokens$ True | SubAbility$ Mark
SVar:Mark:DB$ AlterAttribute | Defined$ Remembered | Attributes$ Suspected | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Fox.YouCtrl+IsSuspected | PresentCompare$ EQ0 | IsPresent2$ Card.Self+!IsSolved | Execute$ Done | TriggerDescription$ Text.
SVar:Done:DB$ AlterAttribute | Defined$ Self | Attributes$ Solved
A:AB$ ChangeZone | Cost$ 1 B Sac<1/CARDNAME/this Case> | Activation$ Solved | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SorcerySpeed$ True | NoReveal$ True | PrecostDesc$ Solved — | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str =
    "Name:Test Dune Fox\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BODY: &str = "Name:Test Forest Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const MARK: &str = "Name:Test Dust Trail\nManaCost:0\nTypes:Instant\nA:SP$ AlterAttribute | ValidTgts$ Creature | Attributes$ Suspected | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Dune Twins\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twin | Description$ Text.\nSVar:Twin:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const REMOVE: &str = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Dusty Mystery";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CASE, BODY, MARK, DOUBLE, REMOVE], &[("test_dust", FOX)]),
        2347,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}

#[test]
fn doubling_suspects_both_tokens_and_one_remaining_prevents_solving() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dune Twins");
    sc.cards(A, Hand, &[NAME, "Test Cold Wind"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    let case =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == NAME)
            .unwrap();
    let text = rules_text(s.st.card_def(case)).join(" ");
    assert!(
        text.contains("suspect it") && text.contains("no suspected Foxes"),
        "{text}"
    );
    let ids: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Suspected { object } => Some(*object),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 2);
    for &id in &ids {
        assert!(s.st.object(id).suspected && chars(&s.st, id).has(Keyword::Menace));
    }
    s.cast("Test Cold Wind").target_object(ids[0]).pass_all();
    assert!(!can_activate(&s, case));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.st.stack.is_empty() && !s.st.object(case).solved);
}

#[test]
fn a_different_suspected_fox_at_resolution_matters_only_under_your_control() {
    for owner in [A, B] {
        let mut sc = scene();
        let case = sc.card(A, Battlefield, NAME);
        let fox = sc.card(owner, Battlefield, "Test Forest Fox");
        sc.card(A, Hand, "Test Dust Trail");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Dust Trail")
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(case).solved, owner == B);
    }
}

#[test]
fn a_solved_case_pays_and_searches_only_as_a_sorcery() {
    let mut sc = scene();
    let case = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Swamp", "Swamp"]);
    sc.cards(A, Hand, &["Test Dust Trail"]);
    let fox = sc.card(A, Battlefield, "Test Forest Fox");
    let mut s = Script::new(sc.build());
    assert!(!can_activate(&s, case));
    s.pass_all().pass_all();
    assert!(s.st.object(case).solved && !can_activate(&s, case));
    for _ in 0..60 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    s.cast("Test Dust Trail").target_object(fox).pass_all();
    assert!(can_activate(&s, case));
    s.tap("Swamp", Black)
        .tap("Swamp", Black)
        .activate(NAME)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(case));
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
    }
}

#[test]
fn wrong_conditions_and_links_are_blocked() {
    for (from, to) in [
        ("PresentCompare$ EQ0", "PresentCompare$ LE1"),
        ("Fox.YouCtrl", "Fox.OppCtrl"),
        ("!IsSolved", "IsSolved"),
        (" | RememberTokens$ True", ""),
        ("Defined$ Remembered", "Defined$ You"),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), CASE.replace(from, to))],
            &[("test_dust".into(), FOX.into())],
            None,
        );
        assert_eq!(lib.blocked.len(), 1, "{to}");
    }
}
