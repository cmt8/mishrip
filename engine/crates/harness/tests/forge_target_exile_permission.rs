//! D-2146. See docs/rules-notes/d2146-target-exile-permission.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quarry Cat";
const FOX: &str = "Test Quarry Fox";
const CAT:&str="Name:Test Quarry Cat
ManaCost:2
Types:Creature Cat
PT:3/2
S:Mode$ Continuous | MayPlay$ True | MayPlayAltManaCost$ 0 | MayPlayLimit$ 1 | MayPlayDontGrantZonePermissions$ True | Affected$ Creature.nonLand | AffectedZone$ Exile | Description$ Text.
AlternateMode:Adventure
Oracle:Text.

ALTERNATE

Name:Test Follow Tracks
ManaCost:0
Types:Sorcery Adventure
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature.YouOwn | SubAbility$ Loan | SpellDescription$ Text.
SVar:Loan:DB$ Effect | StaticAbilities$ Permit | RememberObjects$ Targeted | ForgetOnMoved$ Exile | Duration$ UntilTheEndOfYourNextTurn
SVar:Permit:Mode$ Continuous | Affected$ Card.nonLand+IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.
Oracle:Exile target creature card from your graveyard. You may cast it until the end of your next turn.";
const REMOVE: &str = "Name:Test Ash Blanket\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                CAT,
                REMOVE,
                "Name:Test Quarry Fox\nManaCost:3\nTypes:Creature Fox\nPT:3/3\nOracle:",
            ],
            &[],
        ),
        2146,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn paid(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| *o == OptionDesc::CastSpell { card: id })
}
fn free(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::LimitedCast{card,..} if *card==id))
}
fn main(s: &mut Script, player: PlayerId) {
    for _ in 0..60 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing main phase");
}
#[test]
fn cr_400_7j_only_the_new_card_through_the_end_of_the_next_turn() {
    let mut sc = setup();
    let old = sc.card(A, Exile, FOX);
    let chosen = sc.card(A, Graveyard, FOX);
    sc.card(B, Graveyard, FOX);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Follow Tracks");
    assert_eq!(s.options().len(), 1);
    s.target_object(chosen).pass_all();
    let new = *s
        .st
        .zones
        .exile
        .iter()
        .find(|&&id| id != old && s.name(id) == FOX)
        .unwrap();
    let adventurer = s.find(A, Exile, NAME).unwrap();
    assert!(!paid(&s, old) && paid(&s, new) && paid(&s, adventurer));
    assert!(!free(&s, new));
    main(&mut s, B);
    s.pass();
    assert!(!paid(&s, new));
    main(&mut s, A);
    assert!(paid(&s, new));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        main(game, B);
        main(game, A);
        assert!(!paid(game, new) && paid(game, adventurer));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn price_requires_permission_and_only_works_once_this_turn() {
    let mut sc = setup();
    sc.card(A, Battlefield, NAME);
    let unrelated = sc.card(A, Exile, FOX);
    let chosen = sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    assert!(!free(&s, unrelated));
    s.cast_face("Test Follow Tracks")
        .target_object(chosen)
        .pass_all();
    let new = *s
        .st
        .zones
        .exile
        .iter()
        .find(|&&id| id != unrelated && s.name(id) == FOX)
        .unwrap();
    let adventurer = s.find(A, Exile, NAME).unwrap();
    assert!(!free(&s, unrelated) && free(&s, new) && free(&s, adventurer));
    assert!(!paid(&s, new));
    s.pick(
        "pay zero",
        |_, o| matches!(o,OptionDesc::LimitedCast{card,..} if *card==new),
    )
    .pass_all();
    assert!(s.find(A, Battlefield, FOX).is_some());
    assert!(!free(&s, adventurer));
    main(&mut s, B);
    main(&mut s, A);
    assert!(free(&s, adventurer) && !free(&s, unrelated));
}
#[test]
fn cr_608_2b_another_exile_is_not_the_adventures_move() {
    let mut sc = setup();
    let chosen = sc.card(A, Graveyard, FOX);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.card(A, Hand, "Test Ash Blanket");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Follow Tracks")
        .target_object(chosen)
        .cast("Test Ash Blanket")
        .target_object(chosen)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(!paid(&s, s.find(A, Exile, FOX).unwrap()));
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn reject_different_moves_and_permission_zones() {
    assert!(forge_test_blockers(CAT).is_empty());
    for (from, to) in [
        (
            "AffectedZone$ Exile | MayPlay$ True",
            "AffectedZone$ Graveyard | MayPlay$ True",
        ),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
        ("Destination$ Exile", "Destination$ Hand"),
        (
            "RememberObjects$ Targeted",
            "RememberObjects$ TargetedPlayer",
        ),
    ] {
        assert!(
            !forge_test_blockers(&CAT.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
