//! D-104 part 2: "the life you gained this turn" (`Count$LifeYouGainedThisTurn`), "the life
//! you lost this turn" (`Count$LifeYouLostThisTurn`), "the life your opponents lost this
//! turn" (`Count$LifeOppsLostThisTurn`). Invented cards in Forge's script format, compiled
//! the way real ones are, then played. Rules text: docs/rules-notes/d104-life-this-turn.md.

use engine_core::client::Seat;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn gain(n: u32) -> String {
    card(
        &format!("Test Gain {n}"),
        "W",
        "Sorcery",
        &format!("A:SP$ GainLife | LifeAmount$ {n} | SpellDescription$ Text."),
    )
}

fn drain(n: u32) -> String {
    card(
        &format!("Test Drain {n}"),
        "W",
        "Sorcery",
        &format!("A:SP$ LoseLife | Defined$ You | LifeAmount$ {n} | SpellDescription$ Text."),
    )
}

fn siphon(n: u32) -> String {
    card(
        &format!("Test Siphon {n}"),
        "W",
        "Sorcery",
        &format!(
            "A:SP$ LoseLife | Defined$ Player.Opponent | LifeAmount$ {n} | SpellDescription$ Text."
        ),
    )
}

/// Deals the count to the opponent, so that the opponent's life total shows it.
fn report(name: &str, count: &str) -> String {
    card(
        name,
        "W",
        "Sorcery",
        &format!(
            "A:SP$ DealDamage | Defined$ Player.Opponent | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count${count}"
        ),
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 8]);
    sc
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

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

/// Cast `name` and let it resolve.
fn cast(s: &mut Script, name: &str) {
    s.cast(name).pay();
    settle(s);
}

const GAINED: &str = "LifeYouGainedThisTurn";
const LOST: &str = "LifeYouLostThisTurn";
const OPP_LOST: &str = "LifeOppsLostThisTurn";

// CR 119.3, 119.9 (2026-11-06): each gain is an event; what was gained this turn is their sum.
#[test]
fn gaining_life_twice_adds_up() {
    let mut sc = scenario(&[gain(3), gain(2), report("Test Report", GAINED)]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Gain 3", "Test Gain 2", "Test Report"],
    );
    let mut s = Script::new(sc.build());
    let before = life(&s, P1);
    cast(&mut s, "Test Gain 3");
    cast(&mut s, "Test Gain 2");
    cast(&mut s, "Test Report");
    assert_eq!(life(&s, P1), before - 5);
}

// CR 119.9: gaining 3 and then losing 3 is a gain of 3 and a loss of 3: they are not netted.
#[test]
fn gaining_three_and_losing_three_is_still_gaining_three() {
    let mut sc = scenario(&[
        gain(3),
        drain(3),
        report("Test Gained Report", GAINED),
        report("Test Lost Report", LOST),
    ]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Gain 3",
            "Test Drain 3",
            "Test Gained Report",
            "Test Lost Report",
        ],
    );
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    cast(&mut s, "Test Gain 3");
    cast(&mut s, "Test Drain 3");
    assert_eq!(life(&s, P0), before, "net no change");
    let opp = life(&s, P1);
    cast(&mut s, "Test Gained Report");
    assert_eq!(life(&s, P1), opp - 3, "gained 3");
    let opp = life(&s, P1);
    cast(&mut s, "Test Lost Report");
    assert_eq!(life(&s, P1), opp - 3, "lost 3");
}

// CR 119.9: gaining 0 life is no event (nothing is recorded); "this turn" ends with the turn.
#[test]
fn life_gained_last_turn_is_not_counted() {
    let mut sc = scenario(&[gain(3), report("Test Report", GAINED)]);
    sc.cards(P0, Zone::Hand, &["Test Gain 3", "Test Report"]);
    let mut s = Script::new(sc.build());
    cast(&mut s, "Test Gain 3");
    assert_eq!(s.st.player(P0).life_gained_this_turn, 3);
    let turn = s.st.turn.turn_number;
    // To P0's next turn.
    for _ in 0..5_000 {
        if s.st.turn.turn_number >= turn + 2
            && s.st.turn.active == P0
            && s.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    assert_eq!(s.st.player(P0).life_gained_this_turn, 0);
    let opp = life(&s, P1);
    cast(&mut s, "Test Report");
    assert_eq!(life(&s, P1), opp, "nothing gained this turn");
}

// CR 119.2, 120.3a: damage to a player causes that much life loss; CR 120.3b: infect causes
// poison instead (D-096): no life lost.
#[test]
fn damage_is_life_lost_and_opponents_lost_life_is_summed() {
    let mut sc = scenario(&[siphon(4), report("Test Opp Report", OPP_LOST)]);
    sc.cards(P0, Zone::Hand, &["Test Siphon 4", "Test Opp Report"]);
    let mut s = Script::new(sc.build());
    cast(&mut s, "Test Siphon 4");
    assert_eq!(s.st.player(P1).life_lost_this_turn, 4);
    let opp = life(&s, P1);
    cast(&mut s, "Test Opp Report");
    // The report deals 4, which the opponent also loses; the count was made before.
    assert_eq!(life(&s, P1), opp - 4);
    assert_eq!(
        s.st.player(P1).life_lost_this_turn,
        8,
        "damage causes life loss"
    );
}

fn lifelinker() -> String {
    "Name:Test Lifelinker\nManaCost:W\nTypes:Creature Cleric\nPT:1/1\nK:Lifelink\n\
     A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text."
        .to_string()
}

fn twin_gods() -> String {
    card(
        "Test Twin Gods",
        "1",
        "Enchantment",
        "R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.YouCtrl | ValidTarget$ Permanent,Player | ReplaceWith$ Dmg | Description$ Text.\n\
         SVar:Dmg:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ X\n\
         SVar:X:ReplaceCount$DamageAmount/Twice",
    )
}

// CR 119.9, 120.3a: lifelink gains what damage was really dealt; a replacement that doubles
// the damage doubles the life gained, and the record has what was really gained and lost.
#[test]
fn what_was_really_gained_counts_lifelink_and_a_doubler() {
    let mut sc = scenario(&[
        lifelinker(),
        twin_gods(),
        report("Test Gained Report", GAINED),
    ]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Twin Gods", "Test Lifelinker"],
    );
    sc.cards(P0, Zone::Hand, &["Test Gained Report"]);
    let mut s = Script::new(sc.build());
    let opp = life(&s, P1);
    s.activate("Test Lifelinker").target_player(P1).pass_all();
    assert_eq!(life(&s, P1), opp - 2, "doubled damage");
    assert_eq!(
        s.st.player(P0).life_gained_this_turn,
        2,
        "lifelink gained 2"
    );
    assert_eq!(s.st.player(P1).life_lost_this_turn, 2);
}

fn life_doubler() -> String {
    card(
        "Test Life Doubler",
        "1",
        "Enchantment",
        "R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Gl | Description$ Text.\n\
         SVar:Gl:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\n\
         SVar:X:ReplaceCount$LifeGained/Twice",
    )
}

#[test]
fn a_life_gain_doubler_counts_the_doubled_gain() {
    let mut sc = scenario(&[
        life_doubler(),
        gain(3),
        report("Test Gained Report", GAINED),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Test Life Doubler"]);
    sc.cards(P0, Zone::Hand, &["Test Gain 3", "Test Gained Report"]);
    let mut s = Script::new(sc.build());
    let me = life(&s, P0);
    cast(&mut s, "Test Gain 3");
    assert_eq!(life(&s, P0), me + 6);
    let opp = life(&s, P1);
    cast(&mut s, "Test Gained Report");
    assert_eq!(life(&s, P1), opp - 6, "what was really gained");
}

// What the record shows is public: every seat's view has it, a spectator's too.
#[test]
fn every_seat_sees_what_was_gained_and_lost_this_turn() {
    let mut sc = scenario(&[gain(3), siphon(2)]);
    sc.cards(P0, Zone::Hand, &["Test Gain 3", "Test Siphon 2"]);
    let mut s = Script::new(sc.build());
    cast(&mut s, "Test Gain 3");
    cast(&mut s, "Test Siphon 2");
    for seat in [
        Seat::Player(P0),
        Seat::Player(P1),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let v = seat_view(&s.st, seat);
        assert_eq!(v.players[0].life_gained_this_turn, 3);
        assert_eq!(v.players[0].life_lost_this_turn, 0);
        assert_eq!(v.players[1].life_gained_this_turn, 0);
        assert_eq!(v.players[1].life_lost_this_turn, 2);
    }
}

// The text of a compiled card reads like the printed one.
#[test]
fn the_text_of_life_this_turn() {
    let c = report("Test Words", GAINED);
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Words").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.contains("the amount of life you gained this turn"),
        "{text}"
    );
    let c = report("Test Words", OPP_LOST);
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Words").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.contains("the total life your opponents lost this turn"),
        "{text}"
    );
}

// Not the same record: named, not guessed.
#[test]
fn the_siblings_that_are_not_this_record_stay_blocked() {
    for what in ["LifeYourTeamGainedThisTurn", "LifeYouGainedTimesThisTurn"] {
        let b = forge_test_blockers(&report("Test Blocked", what));
        assert!(b.iter().any(|b| b.contains(what)), "{what}: {b:?}");
    }
}

// CR 604.2, 613.4c: a static "+2/+0 as long as you gained life this turn" looks at the record
// as the layers are worked out: it turns on when life is gained.
#[test]
fn a_static_ability_that_asks_whether_you_gained_life() {
    let brute = card(
        "Test Heartened Brute",
        "1",
        "Creature Ogre",
        "PT:2/2\nS:Mode$ Continuous | Affected$ Card.Self | AddPower$ 2 | CheckSVar$ X | SVarCompare$ GE1 | Description$ Text.\nSVar:X:Count$LifeYouGainedThisTurn",
    );
    let mut sc = scenario(&[brute, gain(3)]);
    sc.cards(P0, Zone::Battlefield, &["Test Heartened Brute"]);
    sc.cards(P0, Zone::Hand, &["Test Gain 3"]);
    let mut s = Script::new(sc.build());
    let id = s
        .find(P0, Zone::Battlefield, "Test Heartened Brute")
        .unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, id).power, Some(2));
    cast(&mut s, "Test Gain 3");
    assert_eq!(engine_core::layers::chars(&s.st, id).power, Some(4));
}

// D-1526. Check the amount once on resolution, then test spells as cast.
const RESOLVED_RULE: &str = "PT:2/4\n\
 A:AB$ Effect | Cost$ T | StaticAbilities$ Rule | SetChosenNumber$ X | SorcerySpeed$ True | SpellDescription$ Text.\n\
 SVar:Rule:Mode$ ReduceCost | ValidCard$ Card.Blue,Card.White | Type$ Spell | Activator$ You | Amount$ Num | Description$ Text.\n\
 SVar:X:Count$LifeYouGainedThisTurn\nSVar:Num:Count$ChosenNumber";
fn offer() -> String {
    card(
        "Test Shieldkeeper",
        "1 W U",
        "Creature Scout",
        RESOLVED_RULE,
    )
}
fn discounted(name: &str, cost: &str) -> String {
    card(
        name,
        cost,
        "Instant",
        "A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.",
    )
}
fn price_scene(n: usize) -> Script {
    let spells = [
        offer(),
        discounted("Test Dawn Spark", "0"),
        discounted("Test Dawn Sun", "2 W"),
        discounted("Test Dawn Sky", "2 U"),
        discounted("Test Dawn Both", "3 W U"),
        discounted("Test Dawn Rain", "2 W U"),
        discounted("Test Dawn Ash", "3"),
        card(
            "Test Dawn Defeat",
            "0",
            "Instant",
            "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
        ),
    ];
    let catalog = forge_test_catalog(&spells.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 1526);
    for p in [P0, P1] {
        sc.library(p, "Plains", 8);
    }
    sc.turn(P0, Step::PostcombatMain);
    for _ in 0..n {
        sc.card(P0, Zone::Battlefield, "Test Shieldkeeper");
    }
    sc.cards(P0, Zone::Battlefield, &["Plains", "Island"]);
    sc.card(P1, Zone::Battlefield, "Plains");
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Dawn Spark",
            "Test Dawn Spark",
            "Test Dawn Spark",
            "Test Dawn Sun",
            "Test Dawn Sky",
            "Test Dawn Rain",
            "Test Dawn Both",
            "Test Dawn Ash",
            "Test Dawn Defeat",
        ],
    );
    sc.card(P1, Zone::Hand, "Test Dawn Sun");
    Script::new(sc.build())
}
#[test]
fn cr_611_2d_discount_survives_the_source_and_is_fixed_when_it_resolves() {
    let mut s = price_scene(1);
    let src = s.find(P0, Zone::Battlefield, "Test Shieldkeeper").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("Spells you cast") || text.contains("spells you cast"),
        "{text}"
    );
    assert!(
        text.contains("life you gained this turn as this ability resolves")
            && text.contains("less to cast this turn"),
        "{text}"
    );
    cast(&mut s, "Test Dawn Spark");
    s.activate("Test Shieldkeeper")
        .pay()
        .cast("Test Dawn Spark")
        .pass_all()
        .cast("Test Dawn Defeat")
        .target_object(src)
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Shieldkeeper").is_some());
    let mut r = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut r] {
        assert!(
            g.can_cast("Test Dawn Sun")
                && g.can_cast("Test Dawn Sky")
                && g.can_cast("Test Dawn Rain")
        );
        assert!(
            !g.can_cast("Test Dawn Both"),
            "a two-color match is one discount"
        );
        cast(g, "Test Dawn Spark");
        assert!(!g.can_cast("Test Dawn Both"));
        assert!(!g.can_cast("Test Dawn Ash"));
        g.pass();
        assert!(!g.can_cast("Test Dawn Sun"));
        g.pass();
        assert_eq!(g.st.turn.step, Step::End);
        cast(g, "Test Dawn Sun");
        assert!(g.can_cast("Test Dawn Sky"));
        assert!(
            !g.can_cast("Test Dawn Rain"),
            "the missing white mana must still be paid"
        );
        cast(g, "Test Dawn Sky");
        assert_eq!(life(g, P0), 45);
    }
    assert_eq!(s.st.state_hash(), r.st.state_hash());
}
#[test]
fn two_independent_reductions_stack_and_expire_at_cleanup() {
    let mut s = price_scene(2);
    cast(&mut s, "Test Dawn Spark");
    cast(&mut s, "Test Dawn Spark");
    for _ in 0..2 {
        s.activate("Test Shieldkeeper").pay().pass_all();
    }
    assert!(s.can_cast("Test Dawn Both"));
    cast(&mut s, "Test Dawn Spark");
    assert!(!s.can_cast("Test Dawn Ash"));
    for _ in 0..5 {
        if s.st.turn.active == P1 {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, P1);
    s.pass();
    assert!(!s.can_cast("Test Dawn Sun"));
}
#[test]
fn two_color_reductions_reject_other_amounts_recipients_and_filters() {
    let c = offer();
    assert!(
        forge_test_blockers(&c).is_empty(),
        "{:?}",
        forge_test_blockers(&c)
    );
    for bad in [
        c.replace("ChosenNumber", "DifferentNumber"),
        c.replace("Activator$ You", "Activator$ Opponent"),
        c.replace("Card.Blue", "Card.Blue+Creature"),
        c.replace("LifeYouGained", "LifeYouLost"),
        c.replace(
            "SetChosenNumber$ X",
            "SetChosenNumber$ X | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn no_discount_if_all_life_is_gained_after_resolution() {
    let mut s = price_scene(1);
    s.activate("Test Shieldkeeper").pay().pass_all();
    cast(&mut s, "Test Dawn Spark");
    cast(&mut s, "Test Dawn Spark");
    assert!(!s.can_cast("Test Dawn Sky"));
}
