//! D-100 part 2: "this turn" look-backs. `Count$ThisTurnEntered_<zone>[_from_<zone>]_<filter>`
//! ("creatures that died this turn") and the card properties `ThisTurnEntered` /
//! `ThisTurnEnteredFrom_<zone>` ("a creature that entered this turn"). Invented cards in
//! Forge's script format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d100-this-turn.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 1] = [(
    "g_1_1_test_squirrel",
    "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
)];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

fn old_bear() -> String {
    card("Test Old Bear", "1 G", "Creature Bear", "PT:2/2")
}

fn wreck() -> String {
    card(
        "Test Wreck",
        "2",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
    )
}

fn muster() -> String {
    card(
        "Test Squirrel Muster",
        "G",
        "Sorcery",
        "A:SP$ Token | TokenScript$ g_1_1_test_squirrel | SpellDescription$ Text.",
    )
}

/// "You gain life equal to <count>".
fn tally(name: &str, count: &str) -> String {
    card(
        name,
        "W",
        "Sorcery",
        &format!("A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count${count}"),
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &TOKENS),
        31,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Plains", "Plains", "Plains", "Plains", "Plains", "Plains", "Forest", "Forest",
            "Forest",
        ],
    );
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        // A generic cost with several kinds of land: pay it with the first kind that can.
        while let Primitive::Allocate { total, per_max, .. } = s.decision().prim.clone() {
            let mut left = total;
            let mut v = vec![0; per_max.len()];
            for (i, m) in per_max.iter().enumerate() {
                v[i] = left.min(*m);
                left -= v[i];
            }
            s.respond(Response::Allocate(v));
        }
        s.pass_all().keep_graveyard_order();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

/// Answer everything with the least it allows until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// To the first main phase of the active player's next turn... of `who`.
fn to_main_of(s: &mut Script, who: PlayerId, at_least_turn: u32) {
    drive_until(s, |s| {
        s.st.turn.turn_number >= at_least_turn
            && s.st.turn.active == who
            && s.st.turn.step == Step::PrecombatMain
    });
}

const DIED: &str = "ThisTurnEntered_Graveyard_from_Battlefield_Creature";

// CR 700.4, 608.2i (2026-11-06): "dies" is "is put into a graveyard from the battlefield", and
// an effect that looks back in time counts what did, whether or not it is still there.
// Forge: `Count$ThisTurnEntered_Graveyard_from_Battlefield_Creature`.
#[test]
fn creatures_that_died_this_turn_are_counted_by_a_later_spell_of_the_same_turn() {
    let mut sc = scenario(&[
        wreck(),
        tally("Test Fallen Tally", DIED),
        bear(),
        old_bear(),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Old Bear"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck", "Test Fallen Tally"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Fallen Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "nothing has died yet");
    // (Cast the other sorcery first in a second game: one of them per priority.)
    let mut sc = scenario(&[
        wreck(),
        tally("Test Fallen Tally", DIED),
        bear(),
        old_bear(),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Old Bear"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck", "Test Fallen Tally"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty());
    s.cast("Test Fallen Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "all three creatures, whoever's");
}

// CR 608.2i: only what happened this turn. The creatures that died on one turn are not
// counted on the next: "this turn" ended with it.
#[test]
fn creatures_that_died_last_turn_are_not_counted() {
    let mut sc = scenario(&[wreck(), tally("Test Fallen Tally", DIED), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck", "Test Fallen Tally"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    let turn = s.st.turn.turn_number;
    to_main_of(&mut s, P0, turn + 2);
    let before = life(&s, P0);
    s.cast("Test Fallen Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before,
        "two creatures died, but two turns ago"
    );
}

// CR 111.7, 704.5d, 700.4: a token that is put into a graveyard has died though it ceases to
// exist; it is not in the graveyard when the count is made.
#[test]
fn a_token_that_died_is_counted() {
    let mut sc = scenario(&[wreck(), muster(), tally("Test Fallen Tally", DIED), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Squirrel Muster", "Test Wreck", "Test Fallen Tally"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Muster").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Squirrel Token").len(), 1);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Squirrel Token").is_empty());
    assert!(
        s.st.zones
            .graveyards
            .iter()
            .flatten()
            .all(|&id| chars(&s.st, id).name != "Test Squirrel Token"),
        "it ceased to exist"
    );
    let before = life(&s, P0);
    s.cast("Test Fallen Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 2, "the Grizzly and the token");
}

// The count's filter is judged on what it last was: "creatures you control" that died, and
// nontoken ones.
#[test]
fn the_filter_of_the_count_is_judged_on_the_dead_creature() {
    let mine = tally(
        "Test Mine Tally",
        "ThisTurnEntered_Graveyard_from_Battlefield_Creature.YouCtrl",
    );
    let nontoken = tally(
        "Test Nontoken Tally",
        "ThisTurnEntered_Graveyard_from_Battlefield_Creature.!token",
    );
    let mut sc = scenario(&[wreck(), muster(), mine, nontoken, bear(), old_bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Old Bear", "Test Old Bear"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Squirrel Muster",
            "Test Wreck",
            "Test Mine Tally",
            "Test Nontoken Tally",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Muster").pay();
    settle(&mut s);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    let before = life(&s, P0);
    s.cast("Test Mine Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 2,
        "the Grizzly and the token are mine"
    );
    let before = life(&s, P0);
    s.cast("Test Nontoken Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "three cards (the token excluded)");
}

// CR 400.7 (2026-11-06): a permanent that left and came back is a new object: it entered
// this turn (the entry is counted once, the first existence is not), and the card left the
// battlefield this turn too.
#[test]
fn a_permanent_that_left_and_came_back_entered_this_turn() {
    let bounce = card(
        "Test Bounce",
        "U",
        "Instant",
        "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let entered = tally(
        "Test Entered Tally",
        "ThisTurnEntered_Battlefield_Creature.YouCtrl",
    );
    let left = tally(
        "Test Left Tally",
        "ThisTurnEntered_Hand_from_Battlefield_Permanent",
    );
    let mut sc = scenario(&[bounce, entered, left, bear(), old_bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Grizzly", "Test Old Bear", "Island"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Bounce", "Test Entered Tally", "Test Left Tally"],
    );
    let mut s = Script::new(sc.build());
    // Nothing entered this turn: the setup's permanents are older than the turn.
    let before = life(&s, P0);
    s.cast("Test Entered Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before,
        "the setup's creatures did not enter this turn"
    );
    s.cast("Test Bounce").target("Test Grizzly").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Grizzly").len(), 0);
    let before = life(&s, P0);
    s.cast("Test Left Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 1,
        "the Grizzly went to its owner's hand"
    );
    // Cast it again: it is a new object that entered this turn.
    let mut sc = scenario(&[
        card(
            "Test Bounce",
            "U",
            "Instant",
            "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.",
        ),
        tally(
            "Test Entered Tally",
            "ThisTurnEntered_Battlefield_Creature.YouCtrl",
        ),
        bear(),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Bounce", "Test Entered Tally"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Bounce").target("Test Grizzly").pay();
    settle(&mut s);
    // The bounced Grizzly is in hand: cast it again.
    assert!(s.find(P0, Zone::Hand, "Test Grizzly").is_some());
    s.cast("Test Grizzly").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Grizzly").len(), 1);
    let before = life(&s, P0);
    s.cast("Test Entered Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 1, "the Grizzly that came back, once");
}

fn banner() -> String {
    card(
        "Test Rally Banner",
        "2",
        "Artifact",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl+ThisTurnEntered | AddPower$ 2 | Description$ Text.",
    )
}

fn stale() -> String {
    card(
        "Test Stale Banner",
        "2",
        "Artifact",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl+!ThisTurnEntered | AddPower$ 1 | Description$ Text.",
    )
}

// CR 400.7 (2026-11-06): a permanent is a new object when it enters; "entered this turn" is
// true of it that turn and of nothing that was there before. Forge `Card.enteredThisTurn`.
// It stops being true as the next turn begins.
#[test]
fn a_creature_that_entered_this_turn_matches_and_stops_matching_next_turn() {
    let mut sc = scenario(&[banner(), stale(), bear(), old_bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Rally Banner", "Test Stale Banner", "Test Old Bear"],
    );
    sc.cards(P0, Zone::Hand, &["Test Grizzly"]);
    let mut s = Script::new(sc.build());
    let old = named(&s, "Test Old Bear")[0];
    assert_eq!(
        chars(&s.st, old).power,
        Some(3),
        "it was here before: +1 only"
    );
    s.cast("Test Grizzly").pay();
    settle(&mut s);
    let new = named(&s, "Test Grizzly")[0];
    assert_eq!(
        chars(&s.st, new).power,
        Some(4),
        "entered this turn: +2, not +1"
    );
    let turn = s.st.turn.turn_number;
    to_main_of(&mut s, P0, turn + 2);
    let new = named(&s, "Test Grizzly")[0];
    assert_eq!(chars(&s.st, new).power, Some(3), "no longer new: +1");
    let old = named(&s, "Test Old Bear")[0];
    assert_eq!(chars(&s.st, old).power, Some(3));
}

// A change of control is not a zone change (CR 400.7: nothing becomes a new object): it
// doesn't make the creature "entered this turn".
#[test]
fn a_change_of_control_is_not_an_entry() {
    let steal = card(
        "Test Steal",
        "1 U",
        "Sorcery",
        "A:SP$ GainControl | ValidTgts$ Creature | NewController$ You | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[
        steal,
        banner(),
        old_bear(),
        tally("Test Entered Tally", "ThisTurnEntered_Battlefield_Creature"),
    ]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Rally Banner", "Island", "Island"],
    );
    sc.cards(P1, Zone::Battlefield, &["Test Old Bear"]);
    sc.cards(P0, Zone::Hand, &["Test Steal", "Test Entered Tally"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Steal").target("Test Old Bear").pay();
    settle(&mut s);
    let bear = named(&s, "Test Old Bear")[0];
    assert_eq!(chars(&s.st, bear).controller, P0);
    assert_eq!(chars(&s.st, bear).power, Some(2), "not an entry: no bonus");
    let before = life(&s, P0);
    s.cast("Test Entered Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "nothing entered");
}

// `ThisTurnEnteredFrom_Battlefield`: a card in a graveyard that came there from the
// battlefield this turn (Forge `Zone.isCardAddedThisTurn`): not one that was there before.
#[test]
fn a_card_in_the_graveyard_that_came_from_the_battlefield_this_turn() {
    let recall = card(
        "Test Retrieve",
        "B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn+ThisTurnEnteredFrom_Battlefield | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[wreck(), recall, bear(), old_bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Swamp"]);
    sc.cards(P0, Zone::Graveyard, &["Test Old Bear"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck", "Test Retrieve"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    s.cast("Test Retrieve");
    assert!(
        s.has(|s, o| s.describe(o) == "target Test Grizzly"),
        "the Grizzly died this turn"
    );
    assert!(
        !s.has(|s, o| s.describe(o) == "target Test Old Bear"),
        "the Old Bear was in the graveyard before the turn"
    );
}

// The shapes that are not built keep a name.
#[test]
fn shapes_not_built_stay_blocked() {
    // A count into the stack (spell copies are not recorded).
    let c = tally("Test Stack Tally", "ThisTurnEntered_Stack_Card");
    let b = forge_test_blockers(&c);
    assert!(
        b.iter()
            .any(|b| b.contains("expr:Count$ThisTurnEntered_Stack_Card")),
        "{b:?}"
    );
    // The property ThisTurnEntered_<zone>: a particular player's zone.
    let c = card(
        "Test Zone Wreck",
        "2",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature.ThisTurnEntered_Graveyard | SpellDescription$ Text.",
    );
    let b = forge_test_blockers(&c);
    assert!(
        b.iter().any(|b| b.contains("ThisTurnEntered<zone>")),
        "{b:?}"
    );
    // Not combined with itself.
    let c = tally(
        "Test Nested Tally",
        "ThisTurnEntered_Battlefield_Creature.ThisTurnEntered",
    );
    let b = forge_test_blockers(&c);
    assert!(
        b.iter()
            .any(|b| b.contains("inside a count of what entered")),
        "{b:?}"
    );
}

// The text of a compiled card reads like the printed one.
#[test]
fn the_text_of_what_died_this_turn() {
    let cat = forge_test_catalog(&[&tally("Test Fallen Tally", DIED)], &TOKENS);
    let id = cat.find("Test Fallen Tally").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.contains("the number of creatures that died this turn"),
        "{text}"
    );
    let cat = forge_test_catalog(&[&banner()], &TOKENS);
    let id = cat.find("Test Rally Banner").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(text.contains("that entered this turn"), "{text}");
}

// Hidden information: the record names no player's cards to the other players. The engine's
// views (`PlayerView`, events) are unchanged by it: nothing of it is in a view.
#[test]
fn the_record_is_cleared_as_a_turn_begins() {
    let mut sc = scenario(&[wreck(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(!s.st.zone_entries.is_empty());
    let turn = s.st.turn.turn_number;
    drive_until(&mut s, |s| s.st.turn.turn_number > turn);
    assert!(
        s.st.zone_entries
            .iter()
            .all(|e| e.to != Zone::Graveyard || e.lki.chars.name != "Test Grizzly"),
        "last turn's moves are gone"
    );
    let _ = P1;
}

const NEW_PERMS: &str = "ThisTurnEntered_Battlefield_Permanent.nonLand+YouCtrl";

// CR 608.2i, 603.6a (2026-11-06): a look-back counts what entered whether or not it is still
// there. A token that was destroyed since, and a creature that was returned to its owner's
// hand since, both entered under your control this turn.
#[test]
fn what_entered_this_turn_and_has_left_still_counts() {
    let bounce = card(
        "Test Bounce",
        "U",
        "Instant",
        "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    // A token that was destroyed.
    let mut sc = scenario(&[
        wreck(),
        muster(),
        tally("Test Arrivals Tally", NEW_PERMS),
        bear(),
    ]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Squirrel Muster", "Test Wreck", "Test Arrivals Tally"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Muster").pay();
    settle(&mut s);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Squirrel Token").is_empty());
    let before = life(&s, P0);
    s.cast("Test Arrivals Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 1, "the token, though it is gone");
    // A creature that was returned to hand: it and the token both entered.
    let mut sc = scenario(&[
        bounce,
        muster(),
        tally("Test Arrivals Tally", NEW_PERMS),
        bear(),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Squirrel Muster",
            "Test Grizzly",
            "Test Bounce",
            "Test Arrivals Tally",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Muster").pay();
    settle(&mut s);
    s.cast("Test Grizzly").pay();
    settle(&mut s);
    s.cast("Test Bounce").target("Test Grizzly").pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty());
    let before = life(&s, P0);
    s.cast("Test Arrivals Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 2,
        "the token, and the Grizzly that went back to hand"
    );
}

// CR 603.6a: a permanent is looked at as it entered, so "under your control" is who
// controlled it then. A token P1 got is taken by P0: it still entered under P1's control.
#[test]
fn under_your_control_is_judged_as_it_entered() {
    let gift = card(
        "Test Squirrel Gift",
        "G",
        "Sorcery",
        "A:SP$ Token | TokenScript$ g_1_1_test_squirrel | TokenOwner$ Opponent | SpellDescription$ Text.",
    );
    let steal = card(
        "Test Steal",
        "1 U",
        "Sorcery",
        "A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let mine = tally("Test My Tally", NEW_PERMS);
    let theirs = tally(
        "Test Opp Tally",
        "ThisTurnEntered_Battlefield_Permanent.nonLand+OppCtrl",
    );
    let mut sc = scenario(&[gift, steal, mine, theirs]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Squirrel Gift",
            "Test Steal",
            "Test My Tally",
            "Test Opp Tally",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Squirrel Gift").pay();
    settle(&mut s);
    let tok = named(&s, "Test Squirrel Token")[0];
    assert_eq!(chars(&s.st, tok).controller, P1);
    s.cast("Test Steal").target("Test Squirrel Token").pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, tok).controller, P0, "now P0's");
    let before = life(&s, P0);
    s.cast("Test My Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "it did not enter under P0's control");
    let before = life(&s, P0);
    s.cast("Test Opp Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 1,
        "it entered under an opponent's control"
    );
}

// D-119: "if another Human entered the battlefield under your control this turn" (Éowyn's
// shape with the card's own words, `Human.StrictlyOther+YouCtrl`): a Human that entered and
// died since counts (the look-back above); the spell itself is not "another"; and the text
// says who controlled it as it entered — "under your control", not "you control".
#[test]
fn another_human_entered_under_your_control() {
    let human = card("Test Village Human", "W", "Creature Human", "PT:1/1");
    let count = tally(
        "Test Human Tally",
        "ThisTurnEntered_Battlefield_Human.StrictlyOther+YouCtrl",
    );
    let mut sc = scenario(&[human, wreck(), count.clone()]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Village Human", "Test Wreck", "Test Human Tally"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Village Human").pay();
    settle(&mut s);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Village Human").is_empty(), "it died");
    let before = life(&s, P0);
    s.cast("Test Human Tally").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 1,
        "the Human that entered and died counts"
    );
    let cat = forge_test_catalog(&[&count], &TOKENS);
    let id = cat.find("Test Human Tally").unwrap();
    let text = card_model::describe::rules_text(cat.get(id)).join(" ");
    assert!(
        text.contains("the number of other Humans that entered under your control this turn"),
        "{text}"
    );
}

// The things counted are cards where the zone isn't the battlefield's.
#[test]
fn the_text_of_cards_put_into_exile() {
    for (count, expect) in [
        (
            "ThisTurnEntered_Exile_Card.!token",
            "the number of nontoken cards put into exile this turn",
        ),
        (
            "ThisTurnEntered_Graveyard_from_Library_Card.YouOwn",
            "cards you own put into a graveyard from a library this turn",
        ),
    ] {
        let c = tally("Test Words Tally", count);
        let cat = forge_test_catalog(&[&c], &TOKENS);
        let id = cat.find("Test Words Tally").unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ");
        assert!(text.contains(expect), "{text}");
    }
}

// D-1523. Changing turns keeps only the preceding turn's entry facts.
fn watcher() -> String {
    card(
        "Test Night Watch",
        "0",
        "Creature Scout",
        "PT:2/2\nK:Flash\nT:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | CheckSVar$ Y | Execute$ Draw | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
       SVar:Draw:DB$ Draw | Defined$ You | NumCards$ 1\nSVar:Y:Count$LastTurnEntered_Battlefield_Creature.YouCtrl+Other",
    ).replace("Oracle:Text.", "Oracle:Flash\\nAt the beginning of each upkeep, if another creature entered the battlefield under your control last turn, draw a card.")
}
fn next_upkeep(s: &mut Script, expected: PlayerId) {
    let n = s.st.turn.turn_number;
    drive_until(s, |g| {
        g.st.turn.turn_number > n && g.st.turn.step == Step::Upkeep
    });
    assert_eq!(s.st.turn.active, expected);
    assert_eq!(s.st.turn.turn_number, n + 1);
}
#[test]
fn cr_608_2i_the_preceding_turn_can_be_an_extra_turn_and_the_entrant_can_have_left() {
    let extra = card(
        "Test Long Day",
        "0",
        "Sorcery",
        "A:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[watcher(), muster(), wreck(), extra]);
    sc.turn(P0, Step::PostcombatMain);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Squirrel Muster",
            "Test Wreck",
            "Test Night Watch",
            "Test Long Day",
        ],
    );
    let mut s = Script::new(sc.build());
    for name in [
        "Test Squirrel Muster",
        "Test Wreck",
        "Test Night Watch",
        "Test Long Day",
    ] {
        s.cast(name).pay();
        settle(&mut s);
    }
    assert!(named(&s, "Test Squirrel Token").is_empty());
    let source = named(&s, "Test Night Watch")[0];
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("another creature entered under your control last turn"),
        "{text}"
    );
    next_upkeep(&mut s, P0);
    assert_eq!(s.st.stack.len(), 1);
    let mut r = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut r] {
        let before = game.st.zones.hands[P0.index()].len();
        game.pass_all();
        assert_eq!(game.st.zones.hands[P0.index()].len(), before + 1);
        next_upkeep(game, P1);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), r.st.state_hash());
}
#[test]
fn cr_603_4_excludes_the_source_and_opposing_entrants_but_counts_off_turn_entries() {
    for off_turn in [false, true] {
        let visitor = card("Test Visitor", "0", "Creature Scout", "PT:1/1\nK:Flash");
        let mut sc = scenario(&[watcher(), visitor]);
        sc.turn(P0, Step::PostcombatMain);
        sc.card(P0, Zone::Hand, "Test Night Watch");
        sc.card(if off_turn { P0 } else { P1 }, Zone::Hand, "Test Visitor");
        let mut s = Script::new(sc.build());
        s.cast("Test Night Watch").pass_all();
        if off_turn {
            next_upkeep(&mut s, P1);
            assert!(s.st.stack.is_empty());
            s.pass().cast("Test Visitor").pass_all();
            next_upkeep(&mut s, P0);
            assert_eq!(s.st.stack.len(), 1);
        } else {
            s.pass().cast("Test Visitor").pass_all();
            next_upkeep(&mut s, P1);
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn other_last_turn_entry_filters_stay_blocked() {
    let good = watcher();
    assert!(
        forge_test_blockers(&good).is_empty(),
        "{:?}",
        forge_test_blockers(&good)
    );
    for bad in [
        good.replace("+Other", ""),
        good.replace("YouCtrl", "OppCtrl"),
        good.replace("CheckSVar$ Y", "CheckSVar$ Y | SVarCompare$ GE2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
