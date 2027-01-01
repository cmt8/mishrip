//! "Each player discards their hand, then draws cards equal to the greatest number of cards a
//! player discarded this way"; "each player draws X cards" (D-113 part 4). Invented cards in
//! Forge's format. Rules text: docs/rules-notes/d113-each-player-draws.md (CR 701.9a, 608.2h,
//! 121.2, 101.4).

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const GALE: &str = "Name:Test Wind Gale\nManaCost:2 U\nTypes:Sorcery\n\
    A:SP$ Discard | Defined$ Player | Mode$ Hand | RememberDiscarded$ True | SubAbility$ DBDraw | SpellDescription$ Text.\n\
    SVar:DBDraw:DB$ Draw | Defined$ Player | NumCards$ X | SubAbility$ DBCleanup\n\
    SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:X:PlayerCountPlayers$HighestValidGraveyard,Library,Exile Card.IsRemembered+YouOwn\n\
    Oracle:Each player discards their hand, then draws cards equal to the greatest number of cards a player discarded this way.";

const BOUNTY: &str = "Name:Test Bounty\nManaCost:X U\nTypes:Sorcery\n\
    A:SP$ Draw | Defined$ Player | NumCards$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\n\
    Oracle:Each player draws X cards.";

fn hand(s: &Script, p: PlayerId) -> usize {
    s.st.zones.hands[p.index()].len()
}

fn settle(s: &mut Script) {
    for _ in 0..200 {
        if s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority && s.who() == P0 {
            return;
        }
        s.pass().keep_graveyard_order();
    }
    panic!("never settled");
}

// CR 701.9a, 608.2h: each player discards their whole hand; the greatest number one player
// discarded (P1's five, the caster's two) is counted once, and every player draws that many —
// P2, who had none, too.
#[test]
fn cr_608_2h_the_greatest_number_a_player_discarded() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GALE, BOUNTY], &[]),
        1,
    );
    for p in [P0, P1, P2] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Wind Gale", "Forest", "Forest"]);
    sc.cards(P1, Zone::Hand, &["Forest"; 5]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Gale").pay();
    settle(&mut s);
    assert_eq!((hand(&s, P0), hand(&s, P1), hand(&s, P2)), (5, 5, 5));
    assert_eq!(s.st.zones.graveyards[P1.index()].len(), 5);
    let cat = forge_test_catalog(&[GALE], &[]);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Wind Gale").unwrap())),
        [
            "Each player discards their hand. Then X is the greatest number of those cards one \
          player owns. Then each player draws X cards."
        ]
    );
}

// CR 608.2h: "each player draws X cards" — X as paid, once, for everyone.
#[test]
fn cr_608_2h_each_player_draws_x() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GALE, BOUNTY], &[]),
        2,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.card(P0, Zone::Hand, "Test Bounty");
    let mut s = Script::new(sc.build());
    s.cast("Test Bounty").x(2).pay();
    settle(&mut s);
    assert_eq!((hand(&s, P0), hand(&s, P1)), (2, 2));
}
