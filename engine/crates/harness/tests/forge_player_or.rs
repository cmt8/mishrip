//! D-105 part 4: one target slot that is a player or a permanent ("target player or
//! planeswalker": Forge `ValidTgts$ Player,Planeswalker`). Invented cards in Forge's script
//! format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d105-player-or.md.

use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const WALKER: &str = "Name:Test Sage Walker\nManaCost:2 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
    A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ You gain 2 life.\n\
    Oracle:[+1]: You gain 2 life.";

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

fn zap(name: &str, filter: &str, dmg: u32) -> String {
    card(
        name,
        "R",
        "Instant",
        &format!(
            "A:SP$ DealDamage | ValidTgts$ {filter} | NumDmg$ {dmg} | SpellDescription$ Text."
        ),
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let mut all: Vec<&str> = cards.iter().map(String::as_str).collect();
    all.push(WALKER);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 4]);
    sc
}

/// The state with `walkers` at loyalty 3 (a planeswalker with none is put into the graveyard).
fn with_loyalty(sc: Scenario, walkers: &[ObjectId]) -> Script {
    let mut st = sc.build();
    for id in walkers {
        st.objects
            .get_mut(id)
            .unwrap()
            .counters
            .insert(card_model::CounterKind::LOYALTY, 3);
    }
    Script::new(st)
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

fn targets(s: &Script) -> Vec<Target> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target { target } => Some(*target),
            _ => None,
        })
        .collect()
}

fn walker_loyalty(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id)
        .counters_of(card_model::CounterKind::LOYALTY)
}

// CR 115.1, 115.4 (2026-11-06): "target player or planeswalker": both players and the
// planeswalker are legal, a creature is not.
#[test]
fn a_player_or_planeswalker_is_one_slot_of_two_kinds() {
    let mut sc = scenario(&[zap("Test Zap", "Player,Planeswalker", 2), bear()]);
    let mine = sc.card(P0, Zone::Battlefield, "Test Sage Walker");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Sage Walker");
    let bear = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Zap");
    let mut s = with_loyalty(sc, &[mine, theirs]);
    s.cast("Test Zap");
    let t = targets(&s);
    assert!(t.contains(&Target::Object(mine)) && t.contains(&Target::Object(theirs)));
    assert!(t.contains(&Target::Player(P0)) && t.contains(&Target::Player(P1)));
    assert!(
        !t.contains(&Target::Object(bear)),
        "a creature is not a planeswalker"
    );
}

// CR 120.3a, 120.3c: damage to the player is life lost, damage to the planeswalker is
// loyalty removed.
#[test]
fn the_damage_goes_to_whichever_was_chosen() {
    let mut sc = scenario(&[zap("Test Zap", "Player,Planeswalker", 2), bear()]);
    let theirs = sc.card(P1, Zone::Battlefield, "Test Sage Walker");
    sc.cards(P0, Zone::Hand, &["Test Zap", "Test Zap"]);
    let mut s = with_loyalty(sc, &[theirs]);
    let before = s.st.players[1].life;
    s.cast("Test Zap").target_player(P1).pay();
    settle(&mut s);
    assert_eq!(s.st.players[1].life, before - 2);
    assert_eq!(walker_loyalty(&s, theirs), 3, "untouched");
    s.cast("Test Zap").target_object(theirs).pay();
    settle(&mut s);
    assert_eq!(walker_loyalty(&s, theirs), 1);
    assert_eq!(s.st.players[1].life, before - 2);
}

// "Target creature or player": a creature and the players, not a planeswalker.
#[test]
fn creature_or_player() {
    let mut sc = scenario(&[zap("Test Arc", "Creature,Player", 2), bear()]);
    let walker = sc.card(P1, Zone::Battlefield, "Test Sage Walker");
    let bear = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Arc");
    let mut s = with_loyalty(sc, &[walker]);
    s.cast("Test Arc");
    let t = targets(&s);
    assert!(t.contains(&Target::Object(bear)) && t.contains(&Target::Player(P1)));
    assert!(!t.contains(&Target::Object(walker)));
    let _ = chars(&s.st, bear);
}

// The text.
#[test]
fn the_text_of_a_player_or_planeswalker() {
    let c = zap("Test Zap", "Player,Planeswalker", 2);
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Zap").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(text.contains("target player or planeswalker"), "{text}");
}
