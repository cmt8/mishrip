//! D-2163. See docs/rules-notes/d2163-sacrifice-then-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Final Study";
const STUDY: &str = "Name:Test Final Study\nManaCost:0\nTypes:Sorcery\nK:Plot:G\n\
A:SP$ Sacrifice | SacValid$ Permanent.YouCtrl | Optional$ True | Amount$ Count$Valid Permanent.YouCtrl | RememberSacrificed$ True | SubAbility$ Read | SpellDescription$ Text.\n\
SVar:Read:DB$ Draw | NumCards$ Count$RememberedSize | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.\\nPlot {G}";
const FOX: &str = "Name:Test Change Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const BIRD: &str = "Name:Test Change Bird\nManaCost:3\nTypes:Creature Bird\nPT:2/2\nK:Mutate:1\nK:Flying\nOracle:Text.";
const VOID: &str = "Name:Test Quiet Void\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[STUDY, FOX, BIRD, VOID], &[]),
        2163,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn choices_range_from_zero_to_every_permanent_even_with_a_graveyard_replacement() {
    for picks in [vec![], vec![0], vec![0, 1]] {
        let mut sc = scene();
        let study = sc.card(A, Hand, NAME);
        let fox = sc.card(A, Battlefield, "Test Change Fox");
        let land = sc.card(A, Battlefield, "Forest");
        sc.card(B, Battlefield, "Test Quiet Void");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(study))
            .join(" ")
            .to_ascii_lowercase();
        assert!(
            text.contains("any number")
                && text.contains("draw that many cards")
                && text.contains("plot"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Card{card} if [fox,land].contains(card)))
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(picks.clone()));
            assert_eq!(
                g.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==A)),
                picks.len()
            );
            assert_eq!(g.st.zones.list(Hand, A).len(), picks.len());
            assert_eq!(g.st.zones.list(Exile, A).len(), picks.len() + 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn one_merged_permanent_counts_once_when_sacrificed() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Change Fox");
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Change Bird", NAME]);
    let mut s = Script::new(sc.build());
    s.cast_with("Test Change Bird")
        .target_object(fox)
        .pay()
        .pass_all()
        .pick("under", |_, o| *o == OptionDesc::Mutate { above: false });
    s.cast(NAME)
        .pass_all()
        .pick("sacrifice", |_, o| *o == OptionDesc::Card { card: fox });
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 3);
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}
#[test]
fn plot_defers_the_choice_until_the_later_spell_resolves() {
    let mut sc = scene();
    let id = sc.card(A, Hand, NAME);
    let land = sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.pick(
        "plot",
        |_, o| matches!(o,OptionDesc::Plot{card,..} if *card==id),
    )
    .pay();
    assert!(s.st.still_there(land) && !s.can_cast_with(NAME));
    for _ in 0..70 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass_all();
    }
    let n = s.st.zones.list(Hand, A).len();
    s.cast_with(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick("land", |_, o| *o == OptionDesc::Card { card: land });
    assert_eq!(s.st.zones.list(Hand, A).len(), n + 1);
}
#[test]
fn remembered_size_requires_a_local_group_and_an_exact_expression() {
    for bad in [
        STUDY.replace("RememberSacrificed$ True | ", ""),
        STUDY.replace("Count$RememberedSize", "Count$RememberedSizeExtra"),
        STUDY.replace("Count$RememberedSize", "Count$RememberedSize/Times.3"),
        STUDY.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
