//! D-1775. Colored symbols and the colors of a card are distinct.
use card_model::{
    CardDest,
    ManaType::{Black, Green, Red},
    describe::rules_text,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEACON: &str = "Name:Test Rally Beacon\nManaCost:2\nTypes:Artifact\n\
R:Event$ LoseMana | ValidPlayer$ You | ActiveZones$ Battlefield | ReplacementResult$ Replaced | ReplaceWith$ Shift | Description$ Text.\n\
SVar:Shift:DB$ ReplaceMana | ReplaceType$ Black\n\
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Inspect | TriggerDescription$ Text.\n\
SVar:Inspect:DB$ PeekAndReveal | Defined$ You | NoReveal$ True | RememberPeeked$ True | SubAbility$ Show\n\
SVar:Show:DB$ PeekAndReveal | Defined$ You | NoPeek$ True | ImprintRevealed$ True | RevealOptional$ True | ConditionCheckSVar$ Marks | ConditionSVarCompare$ GE2 | SubAbility$ Bonus\n\
SVar:Marks:Remembered$ChromaSource\n\
SVar:Bonus:DB$ ManaReflected | ColorOrType$ Color | Produced$ Combo | ReflectProperty$ Is | Amount$ 4 | Valid$ Defined.Imprinted | ConditionPresent$ Card | ConditionDefined$ Imprinted | SubAbility$ Collect\n\
SVar:Collect:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:At the beginning of your first main phase, look at the top card of your library. If it has two or more colored mana symbols, you may reveal it and add four mana in any combination of its colors. Put the card into your hand.";
const MANY: &str = "Name:Test Bright Cat\nManaCost:RG BP\nTypes:Creature Cat\nPT:1/2\nOracle:";
const ONE: &str = "Name:Test Thin Cat\nManaCost:5 RG\nTypes:Creature Cat\nPT:1/2\nOracle:";
const VOID: &str =
    "Name:Test Void Cat\nManaCost:W W\nTypes:Creature Cat\nPT:1/2\nK:Devoid\nOracle:Devoid";
const TWO: &str = "Name:Test Red Cat\nManaCost:R R\nTypes:Creature Cat\nPT:1/2\nOracle:";
fn scene(top: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BEACON, MANY, ONE, VOID, TWO], &[]),
        1775,
    );
    sc.turn(A, Step::Draw);
    sc.library(B, "Island", 8);
    sc.card(A, Battlefield, "Test Rally Beacon");
    if !top.is_empty() {
        sc.card(A, Library, top);
    }
    sc
}
fn start(top: &str) -> Script {
    let mut s = Script::new(scene(top).build());
    let src = s.find(A, Battlefield, "Test Rally Beacon").unwrap();
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("two or more colored mana symbols") && words.contains("four mana"),
        "{words}"
    );
    s.pass_all();
    assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::PrecombatMain, 1));
    s.pass_all();
    s
}
fn pick(s: &mut Script, yes: bool) {
    s.pick(
        "take",
        |_, o| matches!(o,OptionDesc::LibraryCard{to:CardDest::Hand,reveal,..} if *reveal==yes),
    );
}
#[test]
fn cr_107_4_two_symbols_three_colors_public_until_mana_is_added() {
    let name = "Test Bright Cat";
    let mut s = start(name);
    assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
    assert_eq!(s.options().len(), 2);
    assert_eq!(player_view(&s.st, A).revealed.len(), 1);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.st = load_json(&save_json(&s.st)).unwrap();
    pick(&mut s, true);
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    assert_eq!(
        s.options(),
        [Black, Red, Green].map(|mana| OptionDesc::Mana { mana })
    );
    assert_eq!(player_view(&s.st, B).revealed.len(), 1);
    assert!(s.find(A, Library, name).is_some());
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.respond(Response::Allocate(vec![2, 0, 2]));
        assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], 2);
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 2);
        assert!(g.find(A, Hand, name).is_some());
        assert!(player_view(&g.st, B).revealed.is_empty());
        g.pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], 4);
    }
    assert_eq!(s.st.state_hash(), again.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
}
#[test]
fn a_decline_and_an_ineligible_card_look_the_same_to_observers() {
    let mut previous = None;
    for (name, n) in [("Test Bright Cat", 2), ("Test Thin Cat", 1), ("Forest", 1)] {
        let st = scene(name).build();
        let mut s = Script::new(st.clone());
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
        assert_eq!(s.options().len(), n);
        let before = seat_view(&s.st, Seat::Spectator);
        pick(&mut s, false);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::Revealed { .. })),
            0
        );
        assert!(s.find(A, Hand, name).is_some());
        let now = (
            before,
            EventView::new(&st, Seat::Spectator).redact(&s.events),
            seat_view(&s.st, Seat::Spectator),
        );
        if let Some(old) = previous {
            assert_eq!(old, now);
        }
        previous = Some(now);
    }
}
#[test]
fn cr_202_2_reveal_even_when_colorless_and_count_repeated_symbols() {
    for (name, n) in [("Test Void Cat", 0), ("Test Red Cat", 4)] {
        let mut s = start(name);
        pick(&mut s, true);
        assert!(s.find(A, Hand, name).is_some());
        assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], n);
        assert_eq!(s.st.player(A).mana_pool.total(), n);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
    }
}
#[test]
fn cr_121_5_empty_library_is_not_a_failed_draw() {
    let s = start("");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty() && s.st.in_game(A));
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAt { .. } | Event::Drew { .. })),
        0
    );
}
#[test]
fn changed_conditions_and_unclosed_records_stay_blocked() {
    for (from, to) in [
        ("GE2", "GT2"),
        ("Remembered$ChromaSource", "Remembered$ChromaSource.Red"),
        ("NoPeek$ True", "NoPeek$ False"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("Amount$ 4", "Amount$ X"),
        ("Defined.Imprinted", "Defined.Remembered"),
        ("Destination$ Hand", "Destination$ Graveyard"),
    ] {
        let bad = BEACON.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
