//! D-473. See docs/rules-notes/d473-counter-and-cast.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Turnabout
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Graveyard | RememberForCounter$ True | SubAbility$ Roll
SVar:Roll:DB$ ChooseNumber | Min$ 1 | Max$ 3 | Random$ True | Defined$ You | SubAbility$ Drop
SVar:Drop:DB$ Mill | NumCards$ N | Defined$ TargetedController | SubAbility$ Seek
SVar:Seek:DB$ DigUntil | Defined$ TargetedController | Valid$ Card.nonLand+doesNotShareNameWith Remembered | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | ForgetOtherRemembered$ True | ImprintRevealed$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Controller$ TargetedController | Defined$ Remembered | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | SubAbility$ Return
SVar:Return:DB$ ChangeZoneAll | ChangeType$ Card.IsImprinted | Origin$ Exile | Destination$ Library | RandomOrder$ True | LibraryPosition$ -1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
SVar:N:Count$ChosenNumber
Oracle:Text.";
const TARGET: &str = "Name:Test Resolve
ManaCost:0
Types:Instant
A:SP$ GainLife | LifeAmount$ 2
Oracle:Text.";
const SHIELD: &str = "R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.";
const HIT: &str = "Name:Test Hope
ManaCost:7 U
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 5
Oracle:Text.";
const STOP: &str = "Name:Test Undo
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card
Oracle:Text.";
const TERRAIN: [&str; 3] = ["Island", "Swamp", "Forest"];
fn setup(seed: u64, uncounterable: bool, library: &[&str], extra: &[&str]) -> Scenario {
    let target = if uncounterable {
        TARGET.replace("A:SP", &format!("{SHIELD}\nA:SP"))
    } else {
        TARGET.to_string()
    };
    let mut cards = vec![SPELL, &target, HIT, STOP];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Resolve");
    sc.card(B, Hand, "Test Turnabout");
    sc.library(B, "Mountain", 6);
    sc.cards(A, Library, library);
    sc
}
fn names(s: &Script, zone: Zone, player: PlayerId) -> Vec<String> {
    s.st.zones
        .list(zone, player)
        .iter()
        .map(|&id| s.name(id))
        .collect()
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Resolve")
        .pass()
        .cast("Test Turnabout")
        .target("Test Resolve");
    s
}
fn mill(s: &mut Script) -> usize {
    let n = s.st.rng.clone().below(3) as usize + 1;
    s.pass_all();
    if n > 1 {
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::OrderGraveyard));
        assert_eq!(s.options().len(), n);
        assert!(s.st.zones.exile.is_empty());
        s.respond(Response::Order((0..n).rev().collect()));
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::GraveyardOrdered{player:A,cards} if cards.len()==n))
        );
    }
    let grave = names(s, Graveyard, A);
    assert_eq!(&grave[grave.len() - n..], &TERRAIN[3 - n..]);
    n
}
#[test]
fn opponent_mills_then_searches_and_may_decline_including_after_reload() {
    let mut rolls = [false; 3];
    for seed in 1..=40 {
        let mut s = start(setup(
            seed,
            false,
            &[
                "Plains",
                "Test Hope",
                "Test Resolve",
                "Island",
                "Swamp",
                "Forest",
            ],
            &[],
        ));
        let n = mill(&mut s);
        rolls[n - 1] = true;
        assert_eq!(s.who(), A);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(names(&s, Library, A), ["Plains"]);
        assert_eq!(names(&s, Graveyard, B), Vec::<String>::new());
        assert_eq!(names(&s, Graveyard, A)[0], "Test Resolve");
        let [OptionDesc::Card { card }] = s.options() else {
            panic!()
        };
        assert_eq!(s.name(*card), "Test Hope");
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let mut expected = names(g, Exile, A);
            assert_eq!(
                &expected[expected.len() - 2..],
                ["Test Resolve", "Test Hope"]
            );
            let mut rng = g.st.rng.clone();
            expected.reverse();
            rng.shuffle(&mut expected);
            expected.reverse();
            expected.push("Plains".into());
            g.respond(Response::Pick(vec![]));
            assert_eq!(names(g, Library, A), expected);
            assert_eq!(names(g, Library, B), ["Mountain"; 6]);
            assert_eq!(names(g, Graveyard, B), ["Test Turnabout"]);
            assert!(g.st.zones.exile.is_empty() && g.st.stack.is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
        if rolls == [true; 3] {
            break;
        }
    }
    assert_eq!(rolls, [true; 3]);
}
#[test]
fn an_uncounterable_target_still_gets_the_free_cast_and_keeps_its_place() {
    let mut s = start(setup(
        473,
        true,
        &["Test Hope", "Island", "Swamp", "Forest"],
        &[],
    ));
    mill(&mut s);
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|o| o.controller == A));
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 47);
}
#[test]
fn no_match_returns_every_exile_and_exhaustion_is_not_a_draw() {
    for lib in [&["Test Resolve", "Island", "Swamp", "Forest"][..], &[]] {
        let mut s = start(setup(33, false, lib, &[]));
        let n = if !lib.is_empty() {
            mill(&mut s)
        } else {
            s.pass_all();
            0
        };
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.in_game(A) && s.st.zones.exile.is_empty());
        assert_eq!(names(&s, Library, A).len(), lib.len() - n);
        assert_eq!(s.st.stack.len(), 0);
    }
}
#[test]
fn illegal_target_does_not_consume_rng_or_mill() {
    let mut sc = setup(13, false, &TERRAIN, &[]);
    sc.card(A, Hand, "Test Undo");
    let mut s = start(sc);
    let before = s.st.rng.clone();
    s.pass()
        .cast("Test Undo")
        .target("Test Resolve")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.rng, before);
    assert_eq!(names(&s, Library, A), TERRAIN);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_broader_filters_extra_costs_and_other_ranges() {
    for (a, b) in [
        ("Max$ 3", "Max$ 2"),
        ("Random$ True", "Random$ False"),
        (
            "Card.nonLand+doesNotShareNameWith Remembered",
            "Card.nonLand",
        ),
        ("Controller$ TargetedController", "Controller$ You"),
        ("Optional$ True", "Optional$ False"),
        ("LibraryPosition$ -1", "LibraryPosition$ 0"),
        (
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Drop",
        ),
        ("Count$ChosenNumber", "Number$3"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}

#[test]
fn compare_the_targeted_back_face_then_offer_both_legal_faces_of_another_copy() {
    const MODAL: &str = "Name:Test Rain
ManaCost:3
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 4
AlternateMode:Modal
Oracle:Text.

ALTERNATE

Name:Test Hail
ManaCost:0
Types:Creature Elemental
PT:2/2
Oracle:";
    let mut sc = setup(
        77,
        false,
        &["Test Rain", "Island", "Swamp", "Forest"],
        &[MODAL],
    );
    sc.card(A, Hand, "Test Rain");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Hail");
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Turnabout").target_object(spell);
    mill(&mut s);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 2);
    s.cast_face("Test Hail").pass_all();
    assert_eq!(names(&s, Battlefield, A).len(), 1);
    let object = s.st.zones.battlefield[0];
    assert_eq!(engine_core::layers::chars(&s.st, object).name, "Test Hail");
}

#[test]
fn cannot_skip_an_uncastable_hit_to_find_a_later_spell() {
    let bad = "Name:Test Demand
ManaCost:G
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature
Oracle:Text.";
    let mut s = start(setup(
        9,
        false,
        &["Test Hope", "Test Demand", "Island", "Swamp", "Forest"],
        &[bad],
    ));
    mill(&mut s);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(names(&s, Library, A).last().unwrap(), "Test Hope");
    assert!(s.st.zones.exile.is_empty());
}
