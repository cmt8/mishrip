//! "Players can't gain life", "your life total can't change" (D-111, CR 119.7, 119.8): rules
//! about players, on a permanent or carried for a while by a resolved spell. Invented cards
//! in Forge's format. Rules text: docs/rules-notes/d111-modes-and-life.md (CR 119.2–119.5,
//! 119.4b, 119.7–119.9, 120.3a, 120.3f).

use engine_core::events::{DamageTarget, Event};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn cards() -> Vec<String> {
    vec![
        card(
            "Test Life Ban",
            "R",
            "Enchantment",
            "S:Mode$ CantGainLife | ValidPlayer$ Player | Description$ Players can't gain life.",
        ),
        card(
            "Test Healing",
            "W",
            "Instant",
            "A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.",
        ),
        card(
            "Test Linker",
            "W",
            "Creature Cleric",
            "PT:1/1\nK:Lifelink\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.",
        ),
        card(
            "Test Gain Watcher",
            "W",
            "Enchantment",
            "T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDraw | TriggerDescription$ Text.\nSVar:TrigDraw:DB$ Draw | NumCards$ 1",
        ),
        card(
            "Test Stasis",
            "W",
            "Instant",
            "A:SP$ Effect | Duration$ UntilYourNextTurn | StaticAbilities$ STLocked | SpellDescription$ Text.\nSVar:STLocked:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Your life total can't change.",
        ),
        card(
            "Test Bolt",
            "R",
            "Instant",
            "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.",
        ),
        card(
            "Test Drain",
            "B",
            "Instant",
            "A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.",
        ),
        card(
            "Test Blood Book",
            "1",
            "Artifact",
            "A:AB$ Draw | Cost$ PayLife<2> | NumCards$ 1 | SpellDescription$ Text.",
        ),
    ]
}

fn scenario(seed: u64) -> Scenario {
    let all = cards();
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&refs, &[]),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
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
    panic!("drive_until did not converge");
}

fn settle(s: &mut Script) {
    s.pass();
    drive_until(s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P0 && s.st.stack.is_empty()
    });
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.player(p).life
}

// CR 119.7: a player who can't gain life doesn't — an effect's gain, lifelink's (CR
// 120.3f; the damage itself is dealt, CR 120.3a), and no event happens, so "whenever you gain
// life" doesn't trigger (CR 119.9). Without the rule, both gains happen and trigger.
#[test]
fn cr_119_7_players_cant_gain_life() {
    for ban in [true, false] {
        let mut sc = scenario(1);
        if ban {
            sc.card(P1, Zone::Battlefield, "Test Life Ban");
        }
        sc.cards(P0, Zone::Battlefield, &["Plains", "Test Gain Watcher"]);
        let linker = sc.card(P0, Zone::Battlefield, "Test Linker");
        sc.card(P0, Zone::Hand, "Test Healing");
        let mut s = Script::new(sc.build());
        let (life0, life1, hand0) = (life(&s, P0), life(&s, P1), s.st.zones.hands[0].len());
        s.cast("Test Healing").pay();
        settle(&mut s);
        s.pick(
            "ping",
            |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == linker),
        );
        s.target_player(P1);
        settle(&mut s);
        assert_eq!(life(&s, P1), life1 - 2, "the damage is dealt either way");
        let gained = s.count(|e| matches!(e, Event::LifeChanged { player, delta, .. } if *player == P0 && *delta > 0));
        if ban {
            assert_eq!(life(&s, P0), life0);
            assert_eq!(gained, 0, "no life gain event");
            assert_eq!(s.st.zones.hands[0].len(), hand0 - 1, "nothing triggered");
            assert_eq!(s.st.player(P0).life_gained_this_turn, 0);
        } else {
            assert_eq!(life(&s, P0), life0 + 5);
            assert_eq!(gained, 2);
            assert_eq!(s.st.zones.hands[0].len(), hand0 - 1 + 2);
        }
    }
}

// CR 119.8: "your life total can't change" until your next turn (CR 611.2a): damage is still
// dealt but no life is lost (CR 120.3a), a life loss effect does nothing, and a cost of 2 life
// can't be paid (CR 119.8, 119.4); as the controller's next turn begins it ends, and the same
// damage costs life.
#[test]
fn cr_119_8_your_life_total_cant_change() {
    let mut sc = scenario(2);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Test Blood Book"]);
    sc.card(P0, Zone::Hand, "Test Stasis");
    sc.cards(P1, Zone::Battlefield, &["Mountain", "Swamp", "Mountain"]);
    sc.cards(P1, Zone::Hand, &["Test Bolt", "Test Drain", "Test Bolt"]);
    let mut s = Script::new(sc.build());
    let can_pay_book = |s: &Script| {
        s.has(|s, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if s.name(*source) == "Test Blood Book"))
    };
    assert!(can_pay_book(&s), "before: 2 life can be paid");
    s.cast("Test Stasis").pay();
    settle(&mut s);
    assert!(!can_pay_book(&s), "CR 119.8: no life can be paid");
    let life0 = life(&s, P0);
    // P1's turn: burn and drain.
    drive_until(&mut s, |s| {
        s.st.turn.active == P1
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
            && s.who() == P1
    });
    s.cast("Test Bolt").target_player(P0).pay();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P1 && s.st.stack.is_empty()
    });
    s.cast("Test Drain").target_player(P0).pay();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.who() == P1 && s.st.stack.is_empty()
    });
    assert_eq!(
        life(&s, P0),
        life0,
        "neither damage nor the drain changed it"
    );
    assert!(
        s.count(|e| matches!(e, Event::DamageDealt { target: DamageTarget::Player(p), amount: 3, .. } if *p == P0)) >= 1,
        "the damage was dealt"
    );
    assert_eq!(s.st.player(P0).life_lost_this_turn, 0);
    // P0's next turn: it has ended; P1 burns again in P0's upkeep.
    drive_until(&mut s, |s| {
        s.st.turn.active == P0
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
            && s.who() == P0
    });
    assert!(can_pay_book(&s), "the rule ended as P0's turn began");
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Bolt").target_player(P0).pay();
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(life(&s, P0), life0 - 3);
}

#[test]
fn texts_and_shapes() {
    let all = cards();
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let cat = forge_test_catalog(&refs, &[]);
    let text =
        |n: &str| card_model::describe::rules_text(cat.get(cat.find(n).unwrap())).join(" / ");
    assert_eq!(text("Test Life Ban"), "Players can't gain life.");
    assert_eq!(
        text("Test Stasis"),
        "Until your next turn, your life total can't change."
    );
    let mine = card(
        "Test Emperion",
        "8",
        "Artifact",
        "S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Your life total can't change.",
    );
    let lose = card(
        "Test Unlosing",
        "W",
        "Enchantment",
        "S:Mode$ CantLoseLife | ValidPlayer$ Opponent | Description$ Text.",
    );
    let cat = forge_test_catalog(&[&mine, &lose], &[]);
    let text =
        |n: &str| card_model::describe::rules_text(cat.get(cat.find(n).unwrap())).join(" / ");
    assert_eq!(text("Test Emperion"), "Your life total can't change.");
    assert_eq!(text("Test Unlosing"), "Your opponents can't lose life.");
    // Players named in other ways are not read.
    let enchanted = card(
        "Test Curse",
        "B",
        "Enchantment",
        "S:Mode$ CantGainLife | ValidPlayer$ Player.EnchantedBy | Description$ Text.",
    );
    assert!(!forge_test_blockers(&enchanted).is_empty());
}

// CR 119.8: a cost that involves paying life can't be paid — also a mana ability's ("{T},
// Pay 1 life: Add {R}"), so the payment planner doesn't count it: the red spell it alone could
// pay for is no longer offered.
#[test]
fn cr_119_8_a_mana_ability_that_pays_life() {
    let pain = card(
        "Test Pain Land",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Add {R}.",
    );
    let all = [cards(), vec![pain]].concat();
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&refs, &[]), 3);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Test Pain Land"]);
    sc.cards(P0, Zone::Hand, &["Test Stasis", "Test Bolt"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Bolt"), "before: the pain land pays for it");
    s.cast("Test Stasis").pay();
    settle(&mut s);
    assert!(!s.can_cast("Test Bolt"), "no life can be paid for the mana");
}

// CR 119.8 with D-110's mana abilities that are ways of their own: one whose mana carries a
// rider ("that spell can't be countered") and one with an activation condition (metalcraft,
// CR 602.5b). Paying life for either can't happen: neither is offered, neither is counted.
#[test]
fn cr_119_8_mana_abilities_with_riders_or_conditions_that_pay_life() {
    let rider = card(
        "Test Pain Cave",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | AddsNoCounter$ True | SpellDescription$ Add {R}. That spell can't be countered.",
    );
    let mox = card(
        "Test Pain Mox",
        "0",
        "Artifact",
        "A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | Activation$ Metalcraft | PrecostDesc$ Metalcraft — | SpellDescription$ Add {R}. Activate only if you control three or more artifacts.",
    );
    let bauble = "Name:Test Pain Bauble\nManaCost:0\nTypes:Artifact\nOracle:".to_string();
    for source in ["Test Pain Cave", "Test Pain Mox"] {
        let all = [cards(), vec![rider.clone(), mox.clone(), bauble.clone()]].concat();
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&refs, &[]), 4);
        for p in [P0, P1] {
            sc.library(p, "Forest", 20);
        }
        sc.turn(P0, Step::PrecombatMain);
        sc.cards(P0, Zone::Battlefield, &["Plains", source]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Pain Bauble", "Test Pain Bauble"],
        );
        sc.cards(P0, Zone::Hand, &["Test Stasis", "Test Bolt"]);
        let mut s = Script::new(sc.build());
        let offers = |s: &Script| {
            s.has(|s, o| matches!(o, OptionDesc::TapForMana { source: x, .. } if s.name(*x) == source))
        };
        assert!(offers(&s), "{source}: before, offered");
        assert!(
            s.can_cast("Test Bolt"),
            "{source}: before, it pays for the bolt"
        );
        s.cast("Test Stasis").pay();
        settle(&mut s);
        assert!(!offers(&s), "{source}: not offered");
        assert!(!s.can_cast("Test Bolt"), "{source}: not counted");
    }
}
