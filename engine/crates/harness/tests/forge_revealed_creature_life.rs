//! D-2343. See docs/rules-notes/d2343-revealed-creature-life.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const ROOT: &str = "Name:Test Leaf Reader\nManaCost:2\nTypes:Creature Druid\nPT:1/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Creature | DestinationZone$ Library | LibraryPosition$ 0 | RememberChanged$ True | DestinationZone2$ Library | LibraryPosition2$ 0 | SubAbility$ Gain\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ Tough | SubAbility$ Pay\n\
 SVar:Pay:DB$ LoseLife | LifeAmount$ Power | SubAbility$ Take\n\
 SVar:Take:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Tough:Remembered$CardToughness\nSVar:Power:Remembered$CardPower\nOracle:Reveal the top card. Measure a creature before taking it.";
const FISH: &str = "Name:Test Leaf Fish\nManaCost:1\nTypes:Creature Fish\nPT:*/3\n\
 S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | Description$ Text.\nSVar:X:Count$CardsInYourHand\nOracle:Text.";
const BAT: &str = "Name:Test Leaf Bat\nManaCost:2\nTypes:Creature Bat\nPT:2/4\nOracle:";
const ECHO: &str = "Name:Test Leaf Echo\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Double | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ROOT, FISH, BAT, ECHO], &[]),
        2343,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(B, "Forest", 8);
    let attacker = sc.card(A, Battlefield, "Test Leaf Reader");
    (sc, attacker)
}
fn attack(sc: Scenario, attacker: ObjectId) -> Script {
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("toughness") && text.contains("power"),
        "{text}"
    );
    g.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    g
}
#[test]
fn hand_size_power_and_life_events_are_evaluated_before_the_move() {
    let (mut sc, attacker) = scene();
    sc.card(A, Hand, "Forest");
    let top = sc.card(A, Library, "Test Leaf Fish");
    let g = attack(sc, attacker);
    let events = g
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Revealed { player: A, cards } if cards == &[top] => Some("reveal"),
            Event::LifeChanged {
                player: A,
                delta: 3,
                ..
            } => Some("gain"),
            Event::LifeChanged {
                player: A,
                delta: -1,
                ..
            } => Some("loss"),
            Event::ZoneChange {
                old,
                from: Library,
                to: Hand,
                ..
            } if *old == top => Some("take"),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(events, ["reveal", "gain", "loss", "take"]);
    assert_eq!(g.st.player(A).life, 42);
    assert!(g.find(A, Hand, "Test Leaf Fish").is_some());
    assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert!(player_view(&g.st, B).revealed.is_empty());
}
#[test]
fn a_replacement_choice_keeps_the_card_public_and_in_the_library_until_resume() {
    let (mut sc, attacker) = scene();
    sc.cards(A, Battlefield, &["Test Leaf Echo"; 2]);
    let top = sc.card(A, Library, "Test Leaf Bat");
    let mut g = attack(sc, attacker);
    assert_eq!((g.who(), g.kind()), (A, ChoiceKind::ChooseReplacement));
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        assert_eq!(game.st.zones.libraries[A.index()].last(), Some(&top));
        for p in [A, B] {
            assert_eq!(player_view(&game.st, p).revealed[0].id, top);
        }
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.st.player(A).life, 54);
        assert!(game.find(A, Hand, "Test Leaf Bat").is_some());
        assert!(player_view(&game.st, B).revealed.is_empty());
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}
#[test]
fn noncreatures_stay_and_empty_libraries_cause_no_draw() {
    for present in [true, false] {
        let (mut sc, attacker) = scene();
        let top = present.then(|| sc.card(A, Library, "Forest"));
        let g = attack(sc, attacker);
        assert_eq!(
            g.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(present)
        );
        assert_eq!(g.st.zones.libraries[A.index()].last().copied(), top);
        assert_eq!(g.st.player(A).life, 40);
        assert!(g.st.zones.hands[A.index()].is_empty());
        assert!(g.st.in_game(A));
        assert!(player_view(&g.st, B).revealed.is_empty());
    }
}
#[test]
fn altered_destinations_stats_and_visibility_are_not_equivalent() {
    for bad in [
        ROOT.replace("Reveal$ True", "Reveal$ False"),
        ROOT.replace("LibraryPosition$ 0", "LibraryPosition$ -1"),
        ROOT.replace("Remembered$CardPower", "Remembered$CardToughness"),
        ROOT.replace("Destination$ Hand", "Destination$ Exile"),
        ROOT.replace("Defined$ Remembered", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
