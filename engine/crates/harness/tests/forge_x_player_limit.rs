//! D-799. CR 107.3a, 601.2b, 701.20, 800.4a (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LIMIT: &str = "Name:Test Trail Survey\nManaCost:X G\nTypes:Sorcery\n\
 A:SP$ DigUntil | Amount$ X | Valid$ Card.Land | FoundDestination$ Battlefield | Tapped$ True | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True | XMax$ Players | SpellDescription$ Text.\n\
 SVar:Players:PlayerCountPlayers$Amount\nSVar:X:Count$xPaid\nOracle:Reveal cards from your library until X lands are found.";
const FINISH: &str = "Name:Test Final Notice\nManaCost:0\nTypes:Instant\n\
 A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 40 | SpellDescription$ Text.\nOracle:Text.";

fn start(mana: usize, left: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LIMIT, FINISH], &[]),
        799,
    );
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(
        A,
        Library,
        &[
            "Island",
            "Island",
            "Test Elf",
            "Island",
            "Island",
            "Test Golem",
        ],
    );
    for p in [B, C] {
        sc.library(p, "Forest", 6);
    }
    if left {
        sc.life(C, 0);
    }
    let spell = sc.card(A, Hand, "Test Trail Survey");
    sc.card(A, Hand, "Test Final Notice");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("X can't be greater than the number of players")
            && text.contains("X land cards"),
        "{text}"
    );
    s.cast("Test Trail Survey");
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    s
}

#[test]
fn cr_601_2_the_announcement_is_capped_by_both_players_and_mana() {
    for (mana, left, max) in [(6, false, 3), (6, true, 2), (2, false, 1)] {
        let mut game = start(mana, left);
        assert_eq!(game.decision().prim, Primitive::PickNumber { min: 0, max });
        let hash = game.st.state_hash();
        assert!(engine_core::step(&mut game.st, Response::Number(max + 1)).is_err());
        assert_eq!(game.st.state_hash(), hash);
        let mut s = Script::new(load_json(&save_json(&game.st)).unwrap());
        s.x(0).pay().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.st.zones.list(Library, A).len(), 6);
        assert_eq!(s.st.zones.battlefield.len(), mana);
    }
}

#[test]
fn cr_701_20_reveal_the_announced_number_even_if_a_player_has_since_left() {
    let mut s = start(6, false);
    s.x(3)
        .pay()
        .cast("Test Final Notice")
        .target_player(C)
        .pass_all();
    assert_eq!(s.st.players_in_game(), 2);
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==5)),
        1
    );
    let found: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Island")
            .collect();
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|&&id| s.st.object(id).tapped));
    let lib = s.st.zones.list(Library, A);
    assert_eq!(lib.len(), 3);
    assert_eq!(s.name(lib[2]), "Island");
    assert!(lib[..2].iter().all(|&id| s.name(id) != "Island"));
}

#[test]
fn unknown_bounds_and_fixed_amounts_are_blocked() {
    for bad in [
        LIMIT.replace("PlayerCountPlayers$Amount", "PlayerCountOpponents$Amount"),
        LIMIT.replace("Amount$ X", "Amount$ 1"),
        LIMIT.replace("ManaCost:X G", "ManaCost:G"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-1471. The restriction applies to the announced number, not the total payment.
const SEEP: &str = r#"Name:Test Deep Seep
ManaCost:X B
Types:Sorcery
A:SP$ DigUntil | Cost$ XMin1 X B | Defined$ Player.Opponent | Amount$ X | Valid$ Land | RevealedDestination$ Graveyard | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Each opponent reveals cards until they reveal X land cards and puts those cards into their graveyard. X can't be 0."#;
const BYPASS: &str = "Name:Test Moon Stair\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Use | SpellDescription$ Text.\nSVar:Use:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";

fn pit(n: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SEEP, BYPASS, FINISH], &[]),
        1471,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..n {
        sc.card(A, Battlefield, "Swamp");
    }
    sc.cards(A, Hand, &["Test Moon Stair", "Test Final Notice"]);
    let id = sc.card(A, Hand, "Test Deep Seep");
    let s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("X can't be 0.")
    );
    s
}
#[test]
fn a_positive_x_is_required_in_preview_and_announcement() {
    assert!(!pit(1).can_cast("Test Deep Seep"));
    let mut s = pit(3);
    s.cast("Test Deep Seep");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 2 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(0)).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.x(2).pay();
        assert_eq!(g.st.stack[0].x, 2);
        g.pass_all().keep_graveyard_order();
        assert_eq!(
            [A, B, C].map(|p| g.st.zones.list(Library, p).len()),
            [7, 5, 5]
        );
    }
    assert_eq!(s.st.state_hash(), again.st.state_hash());
}
#[test]
fn a_free_cast_cannot_satisfy_the_printed_minimum() {
    let mut s = pit(4);
    s.cast("Test Moon Stair").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 1);
    assert!(s.has(
        |g, o| matches!(o,engine_core::OptionDesc::Card{card} if g.name(*card)=="Test Final Notice")
    ));
}
#[test]
fn other_minima_and_mismatched_payments_arent_the_printed_price() {
    for bad in [
        SEEP.replace("XMin1 X B", "XMin2 X B"),
        SEEP.replace("XMin1 X B", "XMin1 X G"),
        SEEP.replace("XMin1 X B", "XMin1 XMin1 X B"),
        SEEP.replace("Count$xPaid", "Count$YourHand"),
        SEEP.replace("ManaCost:X B", "ManaCost:B"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
