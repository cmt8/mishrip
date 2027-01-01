//! D-1790. All opponents partition first. One player then chooses each pile.
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    player_view, seat_view, step, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Split Verdict";
const SPELL:&str="Name:Test Split Verdict
ManaCost:0
Types:Instant
A:SP$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Divide | SubAbility$ Pay | SpellDescription$ Text.
SVar:Divide:DB$ TwoPiles | Defined$ Remembered | Separator$ Remembered | Chooser$ You | RememberChosen$ True | ValidCards$ Creature.RememberedPlayerCtrl | Zone$ Battlefield
SVar:Pay:DB$ SacrificeAll | Defined$ Remembered | SubAbility$ Done | SpellDescription$ Text.
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const FOX: &str = "Name:Test Night Fox\nManaCost:2 U\nTypes:Creature Fox\nPT:3/2\nOracle:";
const WALL: &str = "Name:Test Frost Wall\nManaCost:W\nTypes:Creature Wall\nPT:0/2\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Bell Choir\nManaCost:2\nTypes:Enchantment\nT:Mode$ ChangesZoneAll | Origin$ Battlefield | Destination$ Graveyard | ValidCards$ Creature | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever one or more creatures die, you gain 2 life.";
const GUARD: &str = "Name:Test Silent Pier\nManaCost:G\nTypes:Enchantment\nS:Mode$ CantSacrifice | ValidCard$ Card.YouCtrl | ValidCause$ SpellAbility.OppCtrl | ForCost$ False | Description$ Text.\nOracle:Text.";
const EXIT: &str = "Name:Test Silent Gate\nManaCost:3\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Send | Description$ Text.\nSVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const F: &str = "Test Night Fox";
const W: &str = "Test Frost Wall";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FOX, WALL, WATCH, GUARD, EXIT], &[]),
        1790,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    while s.who() != A {
        s.pass();
    }
    assert!(
        rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ")
            .contains("you choose one of their piles")
    );
    s.cast(NAME).pay().pass_all();
    s
}
#[test]
fn apnap_public_divisions_precede_controller_choices_and_one_death_batch() {
    let mut sc = scene(C);
    let mine = sc.card(A, Battlefield, F);
    sc.card(A, Battlefield, "Test Bell Choir");
    sc.card(C, Battlefield, "Forest");
    let c = sc.cards(C, Battlefield, &[F, W, F]);
    let b = sc.cards(B, Battlefield, &[W, F]);
    let mut s = cast(sc);
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::SeparateCreatures));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![1, 1])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.respond(Response::Pick(vec![1, 0]));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SeparateCreatures));
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        vec![(C, c[..2].to_vec())]
    );
    let mut resume = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resume] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(
            (g.who(), g.kind()),
            (A, ChoiceKind::ChooseOpposingPile { player: C })
        );
        assert_eq!(
            g.options(),
            [
                OptionDesc::Pile {
                    cards: c[..2].to_vec()
                },
                OptionDesc::Pile { cards: vec![c[2]] }
            ]
        );
        g.respond(Response::Pick(vec![0]));
        assert_eq!(
            (g.who(), g.kind()),
            (A, ChoiceKind::ChooseOpposingPile { player: B })
        );
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        assert_eq!(
            player_view(&g.st, B).public_choices,
            vec![(C, c[..2].to_vec()), (B, vec![b[0]]), (A, c[..2].to_vec())]
        );
    }
    assert_eq!(s.st.state_hash(), resume.st.state_hash());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
        assert_eq!(g.find(A, Battlefield, F), Some(mine));
        assert_eq!(g.find(C, Battlefield, F), Some(c[2]));
        assert_eq!(g.find(C, Battlefield, W), Some(c[1]));
        assert_eq!(g.find(B, Battlefield, W), Some(b[0]));
        assert!(g.find(B, Graveyard, F).is_some());
        assert!(g.find(C, Graveyard, F).is_some());
        assert!(seat_view(&g.st, Seat::Spectator).public_choices.is_empty());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn either_pile_can_be_empty_and_empty_boards_have_no_choice() {
    let s = cast(scene(A));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for first in [false, true] {
        let mut sc = scene(A);
        let id = sc.card(B, Battlefield, F);
        let mut s = cast(sc);
        s.respond(Response::Pick(if first { vec![0] } else { vec![] }));
        assert_eq!(s.kind(), ChoiceKind::ChooseOpposingPile { player: B });
        let bot = ai::HeuristicAgent::new(3, s.st.catalog.clone())
            .decide(&player_view(&s.st, A), s.decision());
        assert_eq!(bot, Response::Pick(vec![usize::from(!first)]));
        s.respond(Response::Pick(vec![usize::from(first)]));
        assert_eq!(s.find(B, Battlefield, F), Some(id));
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn opposing_prohibition_and_destination_replacement_apply_to_chosen_piles() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, "Test Silent Gate");
    sc.card(B, Battlefield, "Test Silent Pier");
    let b = sc.card(B, Battlefield, F);
    sc.card(C, Battlefield, F);
    let mut s = cast(sc);
    for _ in 0..4 {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.find(B, Battlefield, F), Some(b));
    assert!(s.find(C, Exile, F).is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: C, .. })),
        1
    );
}
#[test]
fn other_scopes_choosers_and_piles_are_not_inferred() {
    for bad in [
        SPELL.replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        SPELL.replace("Chooser$ You", "Chooser$ Remembered"),
        SPELL.replace("RememberChosen$ True", "RememberChosen$ False"),
        SPELL.replace("Creature.RememberedPlayerCtrl", "Creature.OppCtrl"),
        SPELL.replace("Zone$ Battlefield", "Zone$ Graveyard"),
        SPELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
