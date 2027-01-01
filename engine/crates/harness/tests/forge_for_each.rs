//! "Each player …", "for each opponent, …" (D-115; Forge `RepeatEach`). Invented cards in
//! Forge's format, played in three- and four-player games. Rules text:
//! docs/rules-notes/d115-for-each.md (CR 101.4, 608.2e, 608.2f, 608.2h, 800.4a–b).

use engine_core::decision::{Primitive, Response};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const TOKENS: [(&str, &str); 1] = [(
    "g_1_1_test_cat",
    "Name:Test Cat Token\nManaCost:no cost\nColors:green\nTypes:Creature Cat\nPT:1/1\nOracle:Text.",
)];

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

/// "This spell deals damage to each player equal to twice the number of nonbasic lands that
/// player controls."
fn toll() -> String {
    card(
        "Test Toll of Progress",
        "1 R",
        "Instant",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBDamage | DamageMap$ True | SpellDescription$ Text.\n\
         SVar:DBDamage:DB$ DealDamage | Defined$ Remembered | NumDmg$ X\n\
         SVar:X:Count$Valid Land.nonBasic+RememberedPlayerCtrl/Times.2",
        "This spell deals damage to each player equal to twice the number of nonbasic lands that player controls.",
    )
}

/// "Each opponent loses life equal to the life they lost this turn."
fn echo() -> String {
    card(
        "Test Echo of Pain",
        "B",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ DBLose | SpellDescription$ Text.\n\
         SVar:DBLose:DB$ LoseLife | Defined$ Remembered | LifeAmount$ X\n\
         SVar:X:PlayerCountRemembered$LifeLostThisTurn",
        "Each opponent loses life equal to the life they lost this turn.",
    )
}

/// "Each player creates a 1/1 green Cat creature token for each untapped land they control."
fn weeds() -> String {
    card(
        "Test Weeds",
        "1 G",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBToken | ChangeZoneTable$ True | SpellDescription$ Text.\n\
         SVar:DBToken:DB$ Token | TokenScript$ g_1_1_test_cat | TokenOwner$ Player.IsRemembered | TokenAmount$ X\n\
         SVar:X:Count$Valid Land.untapped+RememberedPlayerCtrl",
        "Each player creates a 1/1 green Cat creature token for each untapped land they control.",
    )
}

/// "Whenever one or more creature tokens enter, you gain 1 life."
fn watcher() -> String {
    card(
        "Test Token Watcher",
        "2",
        "Artifact",
        "T:Mode$ ChangesZoneAll | ValidCards$ Creature.token | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Whenever one or more creature tokens enter, you gain 1 life.",
    )
}

/// "Each player discards all the cards in their hand, then creates that many 1/1 green Cat
/// creature tokens."
fn erstwhile() -> String {
    card(
        "Test Erstwhile",
        "3 B",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBDiscard | SpellDescription$ Text.\n\
         SVar:DBDiscard:DB$ Discard | Defined$ Player.IsRemembered | Mode$ Hand | RememberDiscarded$ True | SubAbility$ DBToken\n\
         SVar:DBToken:DB$ Token | TokenAmount$ X | TokenScript$ g_1_1_test_cat | TokenOwner$ Player.IsRemembered | SubAbility$ DBCleanup\n\
         SVar:X:Remembered$Amount\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Each player discards all the cards in their hand, then creates that many 1/1 green Cat creature tokens.",
    )
}

/// "Destroy all creatures. Each player loses life equal to the number of creatures they
/// controlled that were destroyed this way."
fn tempest() -> String {
    card(
        "Test Tempest",
        "4 B",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | SubAbility$ DBRepeat | SpellDescription$ Text.\n\
         SVar:DBRepeat:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBLose | SubAbility$ DBCleanup\n\
         SVar:DBLose:DB$ LoseLife | LifeAmount$ X | Defined$ Player.IsRemembered\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:X:RememberedLKI$Valid Card.RememberedPlayerCtrl",
        "Destroy all creatures. Each player loses life equal to the number of creatures they controlled that were destroyed this way.",
    )
}

/// A nonbasic land.
fn ruin() -> String {
    card(
        "Test Ruin",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.",
        "{T}: Add {C}.",
    )
}

/// "Each player shuffles the cards from their hand into their library, then draws that many
/// cards."
fn winds() -> String {
    card(
        "Test Winds of Trade",
        "R",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ ShuffleHand | SpellDescription$ Text.\n\
         SVar:ShuffleHand:DB$ ChangeZoneAll | Defined$ Player.IsRemembered | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | RememberChanged$ True | Shuffle$ True | SubAbility$ WindDraw\n\
         SVar:WindDraw:DB$ Draw | NumCards$ X | Defined$ Player.IsRemembered | SubAbility$ CleanTheWind\n\
         SVar:CleanTheWind:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:X:Remembered$Amount",
        "Each player shuffles the cards from their hand into their library, then draws that many cards.",
    )
}

/// "Exile all creature cards from all graveyards. You gain 1 life for each card exiled this
/// way."
fn honor() -> String {
    card(
        "Test Honor",
        "1 W",
        "Instant",
        "A:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | SubAbility$ DBGainLife | SpellDescription$ Text.\n\
         SVar:DBGainLife:DB$ GainLife | LifeAmount$ X | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:X:Remembered$Amount",
        "Exile all creature cards from all graveyards. You gain 1 life for each card exiled this way.",
    )
}

/// "This spell deals damage to each player equal to half that player's life total, rounded
/// down. Then each opponent mills cards equal to the number of cards in their hand."
fn halving() -> String {
    card(
        "Test Halving",
        "R",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBDamage | DamageMap$ True | SubAbility$ DBMills | SpellDescription$ Text.\n\
         SVar:DBDamage:DB$ DealDamage | Defined$ Remembered | NumDmg$ X\n\
         SVar:X:PlayerCountRemembered$LifeTotal/HalfDown\n\
         SVar:DBMills:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ DBMill\n\
         SVar:DBMill:DB$ Mill | Defined$ Remembered | NumCards$ Y\n\
         SVar:Y:Count$ValidHand Card.RememberedPlayerCtrl",
        "This spell deals damage to each player equal to half that player's life total, rounded down. Then each opponent mills cards equal to the number of cards in their hand.",
    )
}

/// "Each player discards all the cards in their hand, then draws that many cards minus one."
fn bargain() -> String {
    card(
        "Test Bargain",
        "B",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBDiscard | SpellDescription$ Text.\n\
         SVar:DBDiscard:DB$ Discard | Defined$ Player.IsRemembered | Mode$ Hand | RememberDiscarded$ True | SubAbility$ DBDraw\n\
         SVar:DBDraw:DB$ Draw | NumCards$ X | Defined$ Player.IsRemembered | SubAbility$ CleanDrawn\n\
         SVar:CleanDrawn:DB$ Cleanup | ClearRemembered$ True\n\
         SVar:X:Remembered$Amount/Minus.1",
        "Each player discards all the cards in their hand, then draws that many cards minus one.",
    )
}

/// Ghostway's shape for artifacts and enchantments: "Exile each artifact and enchantment you
/// control. Return those cards to the battlefield under their owner's control at the beginning
/// of the next end step."
fn blink_all() -> String {
    card(
        "Test Vanishing Hour",
        "2 W",
        "Instant",
        "A:SP$ ChangeZoneAll | ChangeType$ Artifact.YouCtrl,Enchantment.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ DelTrig | SpellDescription$ Text.\n\
         SVar:DelTrig:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ TrigReturn | TriggerDescription$ Text. | RememberObjects$ RememberedLKI | SubAbility$ DBCleanup\n\
         SVar:TrigReturn:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Battlefield\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile each artifact and enchantment you control. Return those cards to the battlefield under their owner's control at the beginning of the next end step.",
    )
}

/// "Enchant creature. Enchanted creature gets +2/+0."
fn charm() -> String {
    card(
        "Test Battle Charm",
        "R",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.",
        "Enchant creature / Enchanted creature gets +2/+0.",
    )
}

/// "Equipped creature gets +1/+1. Equip {1}."
fn blade() -> String {
    card(
        "Test Plain Blade",
        "1",
        "Artifact Equipment",
        "K:Equip:1\nS:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | AddToughness$ 1 | Description$ Text.",
        "Equipped creature gets +1/+1. / Equip {1}",
    )
}

fn bear() -> String {
    card("Test Bear", "1 G", "Creature Bear", "PT:2/2", "")
}

fn wall() -> String {
    card(
        "Test Stone Wall",
        "1 W",
        "Creature Wall",
        "PT:0/4\nK:Indestructible",
        "Indestructible",
    )
}

fn scenario(players: u8, cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&all, &TOKENS),
        7,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.player(p).life
}

fn cats(s: &Script, p: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|id| {
            let o = s.st.object(**id);
            o.is_token && o.controller == p
        })
        .count()
}

fn settle(s: &mut Script) {
    for _ in 0..200 {
        if s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never settled");
}

/// `p` loses the game and leaves it (CR 800.4a).
fn leave(s: &mut Script, p: PlayerId) {
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LoseGame {
            player: p,
            reason: engine_core::events::LossReason::ZeroLife,
        },
    );
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LeaveGame { player: p },
    );
    assert!(!s.st.in_game(p));
}

fn text(cards: &[String], name: &str) -> Vec<String> {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let cat = forge_test_catalog(&all, &TOKENS);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap()))
}

// CR 608.2f, 608.2h: one action on several players — each player is dealt damage counted
// for that player (twice their nonbasic lands), all of it at once. The spell is cast by a
// player who isn't the active player, in a four-player game.
#[test]
fn cr_608_2f_damage_to_each_player_counted_for_that_player() {
    let mut sc = scenario(4, &[toll(), ruin()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Test Ruin"]);
    sc.cards(P1, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.cards(P2, Zone::Battlefield, &["Test Ruin", "Test Ruin", "Forest"]);
    sc.card(P1, Zone::Hand, "Test Toll of Progress");
    let mut s = Script::new(sc.build());
    let before: Vec<i32> = [P0, P1, P2, P3].iter().map(|p| life(&s, *p)).collect();
    // P0 passes; P1 casts it on P0's turn.
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Toll of Progress").pay();
    settle(&mut s);
    let after: Vec<i32> = [P0, P1, P2, P3].iter().map(|p| life(&s, *p)).collect();
    let lost: Vec<i32> = before.iter().zip(&after).map(|(b, a)| b - a).collect();
    assert_eq!(lost, [2, 0, 4, 0]);
    assert_eq!(
        text(&[toll()], "Test Toll of Progress"),
        [
            "This spell deals damage to each player equal to twice the number of nonbasic lands that player controls."
        ]
    );
}

// CR 608.2h, 800.4a: "the life they lost this turn" is each opponent's own, counted before
// any of them loses life; the controller isn't an opponent, and an opponent who has left the
// game is none of them any more.
#[test]
fn cr_608_2h_each_opponent_loses_what_they_lost_this_turn() {
    let mut sc = scenario(4, &[echo()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    sc.card(P0, Zone::Hand, "Test Echo of Pain");
    let mut s = Script::new(sc.build());
    leave(&mut s, P3);
    s.st.players[P0.index()].life_lost_this_turn = 7;
    s.st.players[P1.index()].life_lost_this_turn = 3;
    s.st.players[P2.index()].life_lost_this_turn = 5;
    s.st.players[P3.index()].life_lost_this_turn = 4;
    let before: Vec<i32> = [P0, P1, P2, P3].iter().map(|p| life(&s, *p)).collect();
    s.cast("Test Echo of Pain").pay();
    settle(&mut s);
    let lost: Vec<i32> = [P0, P1, P2, P3]
        .iter()
        .zip(&before)
        .map(|(p, b)| b - life(&s, *p))
        .collect();
    assert_eq!(lost, [0, 3, 5, 0]);
    assert_eq!(
        text(&[echo()], "Test Echo of Pain"),
        ["Each opponent loses life equal to the amount of life that player lost this turn."]
    );
}

// CR 608.2f, 111.2, 800.4a: each player creates their own number of tokens, all in one event
// (a "one or more tokens enter" trigger triggers once); a player who has left the game is no
// longer one of "each player".
#[test]
fn cr_608_2f_each_player_creates_tokens_in_one_event() {
    let mut sc = scenario(4, &[weeds(), watcher()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Test Token Watcher"],
    );
    sc.cards(P1, Zone::Battlefield, &["Forest", "Forest", "Forest"]);
    let tapped = sc.card(P2, Zone::Battlefield, "Forest");
    sc.tapped(tapped);
    sc.cards(P2, Zone::Battlefield, &["Forest"]);
    sc.cards(P3, Zone::Battlefield, &["Forest", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Weeds");
    let mut s = Script::new(sc.build());
    leave(&mut s, P3);
    let before = life(&s, P0);
    // P0's two Forests pay for it: tapped as it resolves, they make no Cats.
    s.cast("Test Weeds").pay();
    settle(&mut s);
    assert_eq!(
        (cats(&s, P0), cats(&s, P1), cats(&s, P2), cats(&s, P3)),
        (0, 3, 1, 0)
    );
    assert_eq!(life(&s, P0), before + 1, "one event, one trigger");
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { .. })),
        4,
        "four Cats"
    );
}

// CR 608.2e: "each player discards their hand, then creates that many tokens" — everyone
// discards, then everyone creates; "that many" is each player's own number.
#[test]
fn cr_608_2e_each_player_then_that_many_of_their_own() {
    let mut sc = scenario(3, &[erstwhile()]);
    sc.turn(P1, Step::PrecombatMain);
    sc.cards(P1, Zone::Battlefield, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    sc.cards(P1, Zone::Hand, &["Test Erstwhile", "Forest", "Forest"]);
    sc.cards(P0, Zone::Hand, &["Forest", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Erstwhile").pay();
    settle(&mut s);
    assert_eq!((cats(&s, P0), cats(&s, P1), cats(&s, P2)), (3, 2, 0));
    for p in [P0, P1, P2] {
        assert!(s.st.zones.hands[p.index()].is_empty());
    }
    // Every discard came before any token was created.
    let order: Vec<bool> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Discarded { .. } => Some(false),
            Event::TokenCreated { .. } => Some(true),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        [
            false, false, false, false, false, true, true, true, true, true
        ]
    );
    assert_eq!(
        text(&[erstwhile()], "Test Erstwhile"),
        [
            "Each player discards their hand. Then each player creates a number of \
             g_1_1_test_cat tokens equal to the number of those cards that player controlled."
        ]
    );
}

// CR 608.2h: "the creatures they controlled that were destroyed this way" — of each player,
// what was destroyed (an indestructible creature wasn't).
#[test]
fn cr_608_2h_each_player_loses_for_their_creatures_destroyed() {
    let mut sc = scenario(3, &[tempest(), bear(), wall()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Swamp"; 5]);
    sc.cards(P0, Zone::Battlefield, &["Test Bear"]);
    sc.cards(
        P1,
        Zone::Battlefield,
        &["Test Bear", "Test Bear", "Test Stone Wall"],
    );
    sc.cards(P2, Zone::Battlefield, &["Test Stone Wall"]);
    sc.card(P0, Zone::Hand, "Test Tempest");
    let mut s = Script::new(sc.build());
    let before: Vec<i32> = [P0, P1, P2].iter().map(|p| life(&s, *p)).collect();
    s.cast("Test Tempest").pay();
    settle(&mut s);
    let lost: Vec<i32> = [P0, P1, P2]
        .iter()
        .zip(&before)
        .map(|(p, b)| b - life(&s, *p))
        .collect();
    assert_eq!(lost, [1, 2, 0]);
}

// CR 608.2e: everyone shuffles their hand into their library, then each draws as many as they
// shuffled in (a move of all the cards of a zone with no kind named moves every card, as
// Forge's ChangeZoneAll does).
#[test]
fn cr_608_2e_each_player_shuffles_then_draws_that_many() {
    let mut sc = scenario(3, &[winds()]);
    sc.turn(P2, Step::PrecombatMain);
    sc.cards(P2, Zone::Battlefield, &["Mountain"]);
    sc.cards(P2, Zone::Hand, &["Test Winds of Trade", "Plains"]);
    sc.cards(P0, Zone::Hand, &["Plains", "Plains", "Plains", "Plains"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Winds of Trade").pay();
    settle(&mut s);
    let hand = |s: &Script, p: PlayerId| s.st.zones.hands[p.index()].len();
    assert_eq!((hand(&s, P0), hand(&s, P1), hand(&s, P2)), (4, 0, 1));
    assert_eq!(s.st.zones.libraries[P0.index()].len(), 20);
}

// D-069: a move of every card of a kind out of graveyards, remembered — "for each card exiled
// this way" counts what it exiled (every player's).
#[test]
fn a_mass_move_counts_the_cards_it_moved() {
    let mut sc = scenario(3, &[honor(), bear()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.card(P0, Zone::Hand, "Test Honor");
    sc.cards(P1, Zone::Graveyard, &["Test Bear", "Test Bear", "Forest"]);
    sc.cards(P2, Zone::Graveyard, &["Test Bear"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Honor").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3);
    assert_eq!(s.st.zones.graveyards[P1.index()].len(), 1);
}

// CR 608.2h: half of each player's own life total; then each opponent's own hand size
// ("Opponent" is Forge's other spelling of "each opponent").
#[test]
fn cr_608_2h_half_their_life_and_their_hand() {
    let mut sc = scenario(3, &[halving()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.cards(P0, Zone::Hand, &["Test Halving", "Plains"]);
    sc.life(P0, 9);
    sc.life(P1, 20);
    sc.life(P2, 31);
    sc.cards(P1, Zone::Hand, &["Plains", "Plains", "Plains"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Halving").pay();
    settle(&mut s);
    assert_eq!((life(&s, P0), life(&s, P1), life(&s, P2)), (5, 10, 16));
    let gy = |s: &Script, p: PlayerId| s.st.zones.graveyards[p.index()].len();
    // P0's own hand (one Plains) is no opponent's: nothing of P0's is milled.
    assert_eq!((gy(&s, P0), gy(&s, P1), gy(&s, P2)), (1, 3, 0));
}

// CR 608.2e: "draws that many cards minus one", that many being each player's own discards.
#[test]
fn cr_608_2e_that_many_minus_one_of_their_own() {
    let mut sc = scenario(3, &[bargain()]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    sc.cards(P0, Zone::Hand, &["Test Bargain", "Plains", "Plains"]);
    sc.cards(P1, Zone::Hand, &["Plains", "Plains", "Plains", "Plains"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Bargain").pay();
    settle(&mut s);
    let hand = |s: &Script, p: PlayerId| s.st.zones.hands[p.index()].len();
    assert_eq!((hand(&s, P0), hand(&s, P1), hand(&s, P2)), (1, 3, 0));
}

/// Pass, and answer everything else with the first options it allows, until the next turn.
fn to_next_turn(s: &mut Script) {
    let turn = s.st.turn.turn_number;
    for _ in 0..2_000 {
        if s.st.turn.turn_number > turn {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let n = s.options().len();
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..(*min).max(1).min(n)).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..n).collect()),
        };
        s.respond(r);
    }
    panic!("the turn never ended");
}

fn named_on_battlefield(s: &Script, name: &str) -> Vec<engine_core::ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.name(*id) == name)
        .collect()
}

// D-069, D-075, D-081, D-114: a mass move remembers what it exiled, and those cards come back
// at the next end step — the Equipment attached to nothing (CR 301.5c), the Aura attached as
// it enters to a creature its controller chooses (CR 303.4f) or, with no creature to enchant,
// not at all (CR 303.4g: it stays in exile).
#[test]
fn a_mass_move_returns_an_aura_attached_and_an_equipment_unattached() {
    for with_creature in [true, false] {
        let mut sc = scenario(3, &[blink_all(), charm(), blade(), bear()]);
        sc.turn(P0, Step::PrecombatMain);
        sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Plains"]);
        let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
        let aura = sc.card(P0, Zone::Battlefield, "Test Battle Charm");
        let blade = sc.card(P0, Zone::Battlefield, "Test Plain Blade");
        sc.attach(aura, bear);
        sc.attach(blade, bear);
        sc.card(P0, Zone::Hand, "Test Vanishing Hour");
        let mut s = Script::new(sc.build());
        s.cast("Test Vanishing Hour").pay();
        settle(&mut s);
        assert!(named_on_battlefield(&s, "Test Battle Charm").is_empty());
        assert!(named_on_battlefield(&s, "Test Plain Blade").is_empty());
        assert_eq!(s.st.zones.exile.len(), 2, "both exiled");
        if !with_creature {
            // The bear leaves: nothing for the Aura to enchant when it returns.
            engine_core::actions::execute(
                &mut s.st,
                engine_core::actions::GameAction::MoveZone {
                    meld: None,
                    entering: None,
                    object: bear,
                    to: Zone::Graveyard,
                    position: engine_core::zones::LibraryPosition::Top,
                    controller: None,
                    tapped: false,
                    counters: Vec::new(),
                    face: 0,
                    copy: None,
                },
            );
        }
        to_next_turn(&mut s);
        let blade = named_on_battlefield(&s, "Test Plain Blade");
        assert_eq!(blade.len(), 1, "the Equipment returned");
        assert_eq!(s.st.object(blade[0]).attached_to, None, "unattached");
        let aura = named_on_battlefield(&s, "Test Battle Charm");
        if with_creature {
            let bear = named_on_battlefield(&s, "Test Bear");
            assert_eq!(aura.len(), 1, "the Aura returned");
            assert_eq!(s.st.object(aura[0]).attached_to, Some(bear[0]));
        } else {
            assert!(aura.is_empty(), "nothing to enchant: it doesn't enter");
            assert_eq!(s.st.zones.exile.len(), 1, "it stays in exile");
        }
    }
}

// Invariant 15: what isn't understood stays a named blocker.
#[test]
fn shapes_not_built_are_named() {
    let cases = [
        // "You draw a card" in each repetition: an instruction not for that player.
        (
            card(
                "Test Spy",
                "U",
                "Sorcery",
                "A:SP$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ DBDraw | SpellDescription$ Text.\n\
                 SVar:DBDraw:DB$ Draw | Defined$ You | NumCards$ 1",
                "For each opponent, you draw a card.",
            ),
            "RepeatEach:an instruction not for that player",
        ),
        // "You" and "that player" in one amount.
        (
            card(
                "Test Spite",
                "B",
                "Sorcery",
                "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBLose | SpellDescription$ Text.\n\
                 SVar:DBLose:DB$ LoseLife | Defined$ Remembered | LifeAmount$ X\n\
                 SVar:X:Count$Valid Creature.RememberedPlayerCtrl+YouOwn",
                "Each player loses life equal to the number of creatures they control that you own.",
            ),
            "RepeatEach:an amount about that player and You",
        ),
        // What the body remembered, read for all players at once ("gains life equal to its
        // power" of each player's own sacrificed creature).
        (
            card(
                "Test Feast",
                "B",
                "Sorcery",
                "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ DBSac | SpellDescription$ Text.\n\
                 SVar:DBSac:DB$ Discard | Defined$ Player.IsRemembered | Mode$ Hand | RememberDiscarded$ True | SubAbility$ DBLose\n\
                 SVar:DBLose:DB$ LoseLife | Defined$ Player.IsRemembered | LifeAmount$ X | SubAbility$ DBCleanup\n\
                 SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
                 SVar:X:Remembered$CardManaCost",
                "Each player discards their hand, then loses life equal to the total mana value of those cards.",
            ),
            "RepeatEach:an amount about that player of this shape",
        ),
        (
            card(
                "Test Pyre",
                "R",
                "Sorcery",
                "A:SP$ RepeatEach | RepeatCards$ Creature | RepeatSubAbility$ DBDamage | SpellDescription$ Text.\n\
                 SVar:DBDamage:DB$ DealDamage | Defined$ Remembered | NumDmg$ 1",
                "This spell deals 1 damage to each creature.",
            ),
            "RepeatEach:RepeatCards",
        ),
        (
            card(
                "Test Offer",
                "G",
                "Sorcery",
                "A:SP$ RepeatEach | RepeatPlayers$ Player | StartingWith$ You | RepeatSubAbility$ DBDraw | SpellDescription$ Text.\n\
                 SVar:DBDraw:DB$ Draw | Defined$ Remembered | NumCards$ 1",
                "Starting with you, each player draws a card.",
            ),
            "RepeatEach:StartingWith",
        ),
    ];
    for (c, want) in cases {
        let got = forge_test_blockers(&c);
        assert!(got.iter().any(|b| b == want), "{want}: {got:?}");
    }
}

#[test]
fn each_player_loses_a_separately_rounded_third_at_resolution() {
    let third = card(
        "Test Tide Debt",
        "0",
        "Sorcery",
        "A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Collect | SpellDescription$ Text.\n\
        SVar:Collect:DB$ LoseLife | LifeAmount$ N | Defined$ Player.IsRemembered\n\
        SVar:N:PlayerCountRemembered$LifeTotal/ThirdUp",
        "Each player loses a third of their life, rounded up.",
    );
    let mut sc = scenario(3, &[third]);
    sc.turn(P0, Step::PrecombatMain);
    let id = sc.card(P0, Zone::Hand, "Test Tide Debt");
    sc.life(P0, 9);
    sc.life(P1, 20);
    sc.life(P2, 31);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("third of their life, rounded up"), "{text}");
    s.cast("Test Tide Debt").pay();
    settle(&mut s);
    assert_eq!((life(&s, P0), life(&s, P1), life(&s, P2)), (6, 13, 20));
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::DamageDealt { .. }))
    );
}

#[test]
fn players_losing_life_count_once_each_including_the_controller() {
    let debt = card(
        "Test Spring Toll",
        "0",
        "Instant",
        "A:SP$ LoseLife | LifeAmount$ 2 | Defined$ You | SpellDescription$ Text.\n",
        "You lose 2 life.",
    );
    let spell = card(
        "Test Spring Count",
        "0",
        "Sorcery",
        "A:SP$ LoseLife | LifeAmount$ 1 | Defined$ Player | SubAbility$ Collect | SpellDescription$ Text.\n\
        SVar:Collect:DB$ Draw | NumCards$ N\n\
        SVar:N:PlayerCountPlayers$HasPropertyLostLifeThisTurn",
        "Each player loses 1 life. Draw a card for each player who lost life this turn.",
    );
    let mut sc = scenario(3, &[spell, debt]);
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Hand, &["Test Spring Toll", "Test Spring Count"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Toll").pay();
    settle(&mut s);
    s.cast("Test Spring Count").pay();
    settle(&mut s);
    assert_eq!(s.st.zones.hands[P0.index()].len(), 3);
    assert_eq!((life(&s, P0), life(&s, P1), life(&s, P2)), (37, 39, 39));
}
#[test]
fn graveyard_threshold_counts_each_player_at_resolution_including_the_departed_source() {
    let source = card(
        "Test Twilight Clerk",
        "0",
        "Creature Wizard",
        "PT:1/1\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Collect | TriggerDescription$ Text.\n\
        SVar:Collect:DB$ Draw | NumCards$ N\n\
        SVar:N:PlayerCountPlayers$HasPropertyHasCardsInGraveyard_Card_GE7",
        "When this creature dies, draw a card for each player with seven or more cards in their graveyard.",
    );
    let end = card(
        "Test Twilight Exit",
        "0",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
        "Destroy target creature.",
    );
    let mut sc = scenario(3, &[source, end]);
    sc.turn(P0, Step::PrecombatMain);
    let id = sc.card(P0, Zone::Battlefield, "Test Twilight Clerk");
    sc.cards(P0, Zone::Graveyard, &["Forest"; 5]);
    sc.cards(P1, Zone::Graveyard, &["Forest"; 13]);
    sc.cards(P2, Zone::Graveyard, &["Forest"; 6]);
    sc.card(P0, Zone::Hand, "Test Twilight Exit");
    let mut s = Script::new(sc.build());
    s.cast("Test Twilight Exit").target_object(id).pay();
    settle(&mut s);
    assert_eq!(s.st.zones.graveyards[P0.index()].len(), 7);
    assert_eq!(s.st.zones.hands[P0.index()].len(), 2);
}
