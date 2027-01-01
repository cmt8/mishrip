//! D-1054. Public destinations, private orders and one move batch.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GALE: &str = "Name:Test Gale\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ImprintCards$ Valid Creature.attacking | SubAbility$ Owners\n\
SVar:Owners:DB$ RepeatEach | RepeatPlayers$ ImprintedOwner | RepeatSubAbility$ Group | SubAbility$ Clean | SpellDescription$ Text.\n\
SVar:Group:DB$ RepeatEach | RepeatCards$ Card.IsImprinted+RememberedPlayerOwn | ChooseOrder$ RememberedPlayer | RepeatSubAbility$ Choose\n\
SVar:Choose:DB$ GenericChoice | Defined$ RememberedOwner | ShowCurrentCard$ Remembered | Choices$ First,Last\n\
SVar:First:DB$ ChangeZone | Defined$ RememberedCard | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0\n\
SVar:Last:DB$ ChangeZone | Defined$ RememberedCard | Origin$ Battlefield | Destination$ Library | LibraryPosition$ -1\n\
SVar:Clean:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const LEND: &str = "Name:Test Swift Loan\nManaCost:0\nTypes:Instant\n\
A:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SpellDescription$ Text.\nOracle:Text.";
const NAMES: [&str; 4] = [
    "Test North Wind",
    "Test South Wind",
    "Test East Wind",
    "Test West Wind",
];
fn scene() -> Scenario {
    let cards = NAMES.map(|name| {
        format!("Name:{name}\nManaCost:1\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:Text.")
    });
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GALE, LEND, &cards[0], &cards[1], &cards[2], &cards[3]],
            &[],
        ),
        1054,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(B, Hand, "Test Gale");
    sc
}
fn send(s: &mut Script, ids: &[ObjectId]) {
    s.pass_all();
    for &attacker in ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass().cast("Test Gale").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseLibraryTops);
}
fn pick(s: &mut Script, ids: &[ObjectId]) {
    let picks = ids
        .iter()
        .map(|&card| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
}
#[test]
fn owners_choose_in_turn_order_before_any_move_even_for_a_borrowed_attacker() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, NAMES[0]);
    let borrowed = sc.card(B, Battlefield, NAMES[1]);
    let stays = sc.card(A, Battlefield, NAMES[2]);
    sc.card(A, Hand, "Test Swift Loan");
    let mut s = Script::new(sc.build());
    let card = s.find(B, Hand, "Test Gale").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("each attacking creature") && text.contains("top or bottom"),
        "{text}"
    );
    s.cast("Test Swift Loan").target_object(borrowed).pass_all();
    send(&mut s, &[own, borrowed]);
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), &[OptionDesc::Card { card: own }]);
    pick(&mut s, &[own]);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(s.who(), B);
    assert_eq!(s.options(), &[OptionDesc::Card { card: borrowed }]);
    assert_eq!(player_view(&s.st, B).public_choices, vec![(A, vec![own])]);
    assert!(s.st.zones.battlefield.contains(&own) && s.st.zones.battlefield.contains(&borrowed));
    pick(&mut s, &[]);
    assert_eq!(
        s.st.zones.libraries[A.index()].last().copied(),
        s.find(A, Library, NAMES[0])
    );
    assert_eq!(
        s.st.zones.libraries[B.index()].first().copied(),
        s.find(B, Library, NAMES[1])
    );
    assert!(s.st.zones.battlefield.contains(&stays));
    assert!(s.st.stack.is_empty());
}
#[test]
fn order_each_end_privately_without_changing_public_events() {
    let mut sc = scene();
    let ids = sc.cards(A, Battlefield, &NAMES);
    let mut s = Script::new(sc.build());
    send(&mut s, &ids);
    pick(&mut s, &ids[0..2]);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ScryOrder));
    assert!(player_view(&s.st, B).decision.is_none());
    let state = s.st.clone();
    let now = NAMES.map(|name| s.find(A, Library, name).unwrap());
    let order = |first: usize| {
        let mut game = Script::new(load_json(&save_json(&state)).unwrap());
        game.respond(Response::Order(vec![first, 1 - first]));
        assert_eq!((game.who(), game.kind()), (A, ChoiceKind::OrderBottom));
        assert!(player_view(&game.st, B).decision.is_none());
        game.respond(Response::Order(vec![1 - first, first]));
        let lib = &game.st.zones.libraries[A.index()];
        assert_eq!(lib.len(), 9);
        assert_eq!(
            [lib[8], lib[7], lib[1], lib[0]],
            [now[first], now[1 - first], now[3 - first], now[2 + first]]
        );
        EventView::new(&state, Seat::Spectator).redact(&game.events)
    };
    assert_eq!(order(0), order(1));
}
#[test]
fn a_commander_redirected_before_placement_is_absent_from_the_order_prompt() {
    let mut sc = scene();
    let commander = sc.commander(A, Battlefield, NAMES[0]);
    let other = sc.card(A, Battlefield, NAMES[1]);
    let mut s = Script::new(sc.build());
    send(&mut s, &[commander, other]);
    pick(&mut s, &[commander, other]);
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("command zone", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, NAMES[0]).is_some());
    assert_eq!(
        s.st.zones.libraries[A.index()].last().copied(),
        s.find(A, Library, NAMES[1])
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn no_attackers_means_no_choices() {
    let mut sc = scene();
    let troop = sc.card(A, Battlefield, NAMES[0]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Gale").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty() && s.st.zones.battlefield.contains(&troop));
}
#[test]
fn reject_wrong_chooser_mismatched_positions_or_extra_instructions() {
    for bad in [
        GALE.replace("ImprintedOwner", "ImprintedController"),
        GALE.replace("RememberedPlayerOwn", "RememberedPlayerCtrl"),
        GALE.replace("Defined$ RememberedOwner", "Defined$ You"),
        GALE.replace("LibraryPosition$ -1", "LibraryPosition$ 1"),
        GALE.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        GALE.replace("ClearImprinted$ True", "ClearImprinted$ True | Draw$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
