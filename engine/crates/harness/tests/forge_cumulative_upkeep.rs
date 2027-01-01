//! Cumulative upkeep (D-113, CR 702.24): an age counter at the beginning of each of your
//! upkeeps, then pay the cost once for each age counter — in full or not at all — or
//! sacrifice the permanent. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d113-cumulative-upkeep.md (CR 702.24a, 702.24b, 122.1, 118.3, 119.4,
//! 603.4).

use card_model::CounterKind;
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn upkeep_card(name: &str, cost: &str) -> String {
    format!(
        "Name:{name}\nManaCost:U\nTypes:Enchantment\nK:Cumulative upkeep:{cost}\n\
         Oracle:Cumulative upkeep {{1}} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)"
    )
}

/// "If one or more counters would be put on a permanent you control by an effect, twice
/// that many are put on it instead."
const SEASON: &str = "Name:Test Age Season\nManaCost:G\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
    SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\n\
    Oracle:Text.";

fn age() -> CounterKind {
    CounterKind::Named(card_model::CounterName::new("age").unwrap())
}

fn scenario(cards: &[&str], seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    // P1's turn: P0's upkeep comes next.
    sc.turn(P1, Step::End);
    sc
}

/// Pass priority (answering anything else with the least it allows) until P0 is asked
/// whether to pay, or nothing waits for that any more (`upkeep` of P0 is over).
fn to_payment(s: &mut Script) -> bool {
    for _ in 0..500 {
        if s.kind() == ChoiceKind::PayUnlessCost {
            return true;
        }
        if s.st.turn.active == P0 && s.st.turn.step == Step::Draw {
            return false;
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
    panic!("never got there");
}

fn answer(s: &mut Script, pay: bool) {
    let want = if pay {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    let i = s.options().iter().position(|o| *o == want).unwrap();
    s.respond(Response::Pick(vec![i]));
    if pay {
        s.pay();
    }
}

fn ages(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(age())
}

// CR 702.24a: at the beginning of your upkeep, an age counter, then pay the cost for each age
// counter or sacrifice it. One counter, {1}: paid, it stays. Next upkeep, two counters, {2}:
// declined, it is sacrificed.
#[test]
fn cr_702_24a_an_increasing_cost() {
    let remora = upkeep_card("Test Remora", "1");
    let mut sc = scenario(&[&remora], 1);
    let r = sc.card(P0, Zone::Battlefield, "Test Remora");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    let mut s = Script::new(sc.build());
    assert!(to_payment(&mut s));
    assert_eq!(ages(&s, r), 1);
    let untapped = |s: &Script| {
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Island" && !s.st.object(id).tapped)
            .count()
    };
    answer(&mut s, true);
    assert_eq!(untapped(&s), 2, "{{1}} paid");
    assert!(s.st.zones.battlefield.contains(&r));
    // To P0's next upkeep.
    for _ in 0..2000 {
        if s.st.turn.active == P1 {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            let r = match &s.decision().prim {
                Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
                Primitive::PickNumber { min, .. } => Response::Number(*min),
                Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
            };
            s.respond(r);
        }
    }
    assert!(to_payment(&mut s));
    assert_eq!(ages(&s, r), 2);
    answer(&mut s, false);
    assert!(!s.st.zones.battlefield.contains(&r), "sacrificed");
    assert!(s.count(|e| matches!(e, Event::Sacrificed { .. })) >= 1);
    let cat = forge_test_catalog(&[&remora], &[]);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Remora").unwrap())),
        [
            "At the beginning of your upkeep, put an age counter on this enchantment. Then you \
          may pay {1} for each age counter on this enchantment. If you don't, sacrifice this \
          enchantment."
        ]
    );
}

// CR 702.24a, 118.3: "pay {U} for each age counter" with two counters is {U}{U} — paid in
// full or not at all; with one Island it can't be, so nobody is asked and it is sacrificed.
#[test]
fn cr_702_24a_paid_in_full_or_not_at_all() {
    let wall = upkeep_card("Test Blue Wall", "U");
    let mut sc = scenario(&[&wall], 2);
    let w = sc.card(P0, Zone::Battlefield, "Test Blue Wall");
    sc.cards(P0, Zone::Battlefield, &["Island", "Mountain", "Mountain"]);
    sc.counters(w, age(), 1);
    let mut s = Script::new(sc.build());
    assert!(
        !to_payment(&mut s),
        "{{U}}{{U}} can't be paid with one Island"
    );
    assert!(!s.st.zones.battlefield.contains(&w), "sacrificed");
    assert!(s.count(|e| matches!(e, Event::UnlessPaid { paid: false, .. })) >= 1);
}

// CR 122.1, 614.1a: the age counter is put on by the ability (an effect): a replacement
// effect doubling counters applies — two age counters, so the cost is {2} at once.
#[test]
fn cr_702_24a_the_age_counter_is_an_ordinary_counter() {
    let remora = upkeep_card("Test Remora", "1");
    let mut sc = scenario(&[&remora, SEASON], 3);
    let r = sc.card(P0, Zone::Battlefield, "Test Remora");
    sc.card(P0, Zone::Battlefield, "Test Age Season");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    let mut s = Script::new(sc.build());
    assert!(to_payment(&mut s));
    assert_eq!(ages(&s, r), 2);
    answer(&mut s, true);
    let tapped =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Island" && s.st.object(id).tapped)
            .count();
    assert_eq!(tapped, 2);
}

// CR 702.24a, 119.4: a life cost for each counter is that much life, paid like any.
#[test]
fn cr_702_24a_life_for_each_counter() {
    let pact = upkeep_card("Test Blood Pact", "PayLife<2>");
    let mut sc = scenario(&[&pact], 4);
    let p = sc.card(P0, Zone::Battlefield, "Test Blood Pact");
    sc.counters(p, age(), 2);
    let mut s = Script::new(sc.build());
    let life0 = s.st.player(P0).life;
    assert!(to_payment(&mut s));
    answer(&mut s, true);
    assert_eq!(s.st.player(P0).life, life0 - 6, "3 counters, 2 life each");
    assert!(s.st.zones.battlefield.contains(&p));
}

// CR 702.24a: "if this permanent is on the battlefield" — gone before the ability resolves,
// nothing is asked or paid.
#[test]
fn cr_702_24a_gone_before_it_resolves() {
    let remora = upkeep_card("Test Remora", "1");
    let bounce = "Name:Test Unsummon Spell\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Enchantment | TgtPrompt$ Text | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\n\
        Oracle:Return target enchantment to its owner's hand.";
    let mut sc = scenario(&[&remora, bounce], 5);
    let r = sc.card(P0, Zone::Battlefield, "Test Remora");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.card(P0, Zone::Hand, "Test Unsummon Spell");
    let mut s = Script::new(sc.build());
    for _ in 0..200 {
        if !s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority && s.who() == P0 {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.stack.len(), 1, "the upkeep ability waits");
    s.cast("Test Unsummon Spell").target_object(r).pay();
    assert!(!to_payment(&mut s), "nothing to pay for");
    assert!(s.find(P0, Zone::Hand, "Test Remora").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::UnlessPaid { .. })), 0);
}

#[test]
fn what_stays_blocked() {
    // A compound sacrifice and snow mana remain blocked. A description
    // after a supported cost is text only.
    assert_eq!(
        forge_test_blockers(&upkeep_card("Test Odd Upkeep", "PayLife<1>:Pay 1 life.")),
        Vec::<String>::new()
    );
    for (cost, b) in [
        (
            "Sac<2/Land>:Sacrifice two lands.",
            "kw:Cumulative upkeep cost Sac",
        ),
        ("S", "cost:S"),
    ] {
        let got = forge_test_blockers(&upkeep_card("Test Odd Upkeep", cost));
        assert_eq!(got, [b], "{cost}");
    }
}

// D-1859. The cost scales after the age counter replacement.
// One choice pays for all counters together.
const EATER: &str = "Name:Test Fog Eater\nManaCost:1\nTypes:Creature Beast\nPT:5/5\nK:Cumulative upkeep:Sac<1/Creature>:Sacrifice a creature.\nOracle:Cumulative upkeep—Sacrifice a creature.";
const FODDER: &str = "Name:Test Fog Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\nOracle:";
const SAFE: &str = "Name:Test Fog Stone\nManaCost:1\nTypes:Creature Golem\nPT:1/1\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";

fn pay_sacrifices(s: &mut Script, n: usize) {
    assert!(s.options().iter().any(|o|matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.as_ref().is_some_and(|ch|ch.count as usize==n))));
    s.pick("sacrifice for upkeep", |_, o| {
        matches!(o, OptionDesc::PayCost { .. })
    })
    .pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
}

#[test]
fn cr_702_24a_pay_all_in_one_choice_and_include_the_source() {
    let mut sc = scenario(&[EATER, FODDER, SAFE, SEASON], 1859);
    let id = sc.card(P0, Zone::Battlefield, "Test Fog Eater");
    let wisps = sc.cards(P0, Zone::Battlefield, &["Test Fog Wisp"; 2]);
    sc.card(P0, Zone::Battlefield, "Test Age Season");
    sc.card(P0, Zone::Battlefield, "Test Fog Stone");
    sc.card(P1, Zone::Battlefield, "Test Fog Wisp");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("you may sacrifice a creature for each age counter"),
        "{text}"
    );
    assert!(to_payment(&mut s));
    assert_eq!(ages(&s, id), 2);
    pay_sacrifices(&mut s, 2);
    assert_eq!(s.options().len(), 3);
    assert!(s.options().contains(&OptionDesc::Card { card: id }));
    assert_eq!(
        s.count(|e| matches!(e, Event::UnlessPaid { paid: true, .. })),
        1
    );
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let picks = g
            .options()
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                matches!(o,OptionDesc::Card{card} if wisps.contains(card)).then_some(i)
            })
            .collect();
        g.respond(Response::Pick(picks));
        if g.decision().prim == Primitive::Order {
            g.respond(Response::Order(vec![0, 1]));
        }
        assert!(g.st.zones.battlefield.contains(&id));
        assert_eq!(g.st.zones.list(Zone::Graveyard, P0).len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_partial_payment_and_sacrificing_the_source_is_a_payment() {
    for enough in [true, false] {
        let mut sc = scenario(&[EATER, FODDER], 1859);
        let id = sc.card(P0, Zone::Battlefield, "Test Fog Eater");
        let wisp = sc.card(P0, Zone::Battlefield, "Test Fog Wisp");
        if !enough {
            sc.counters(id, age(), 2);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(to_payment(&mut s), enough);
        if enough {
            pay_sacrifices(&mut s, 1);
            s.pick("source", |_, o| *o == OptionDesc::Card { card: id });
        }
        assert!(!s.st.zones.battlefield.contains(&id));
        assert!(s.st.zones.battlefield.contains(&wisp));
        assert_eq!(
            s.count(|e| matches!(e,Event::UnlessPaid{paid,..} if *paid==enough)),
            1
        );
    }
}

#[test]
fn land_upkeep_can_be_paid_or_declined() {
    let storm = upkeep_card("Test Fog Storm", "Sac<1/Land>:Sacrifice a land.");
    for pay in [true, false] {
        let mut sc = scenario(&[&storm], 1859);
        let id = sc.card(P0, Zone::Battlefield, "Test Fog Storm");
        let island = sc.card(P0, Zone::Battlefield, "Island");
        let mut s = Script::new(sc.build());
        assert!(to_payment(&mut s));
        if pay {
            pay_sacrifices(&mut s, 1);
            s.pick("land", |_, o| *o == OptionDesc::Card { card: island });
        } else {
            answer(&mut s, false);
        }
        assert_eq!(s.st.zones.battlefield.contains(&id), pay);
        assert_eq!(s.st.zones.battlefield.contains(&island), !pay);
    }
}
