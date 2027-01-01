//! Counters with rules of their own (D-101): keyword counters (CR 122.1b, 613.1f, 613.7c),
//! shield counters (122.1c), stun counters (122.1d), finality counters (122.1h), and
//! proliferate over them (701.34a). Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d101-rule-counters.md.

use card_model::{CounterKind, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::client::{EventView, Seat};
use engine_core::events::{Event, Instead, TapCause};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn flying() -> CounterKind {
    CounterKind::of_keyword(Keyword::Flying).unwrap()
}

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn spell(name: &str, ability: &str, oracle: &str) -> String {
    card(
        name,
        "B",
        "Instant",
        &format!("A:SP$ {ability} | SpellDescription$ Text."),
        oracle,
    )
}

fn bear() -> String {
    card("Test Bear", "1 G", "Creature Bear", "PT:2/2", "")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut all = cards.to_vec();
    let b = bear();
    all.push(&b);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 53);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn with(mut st: GameState, id: ObjectId, kind: CounterKind, n: u32) -> GameState {
    st.objects.get_mut(&id).unwrap().counters.insert(kind, n);
    st.generation += 1;
    st
}

fn has(st: &GameState, id: ObjectId, k: Keyword) -> bool {
    engine_core::layers::chars(st, id).has(k)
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
            // As evenly as allowed: what each must get, then one more each in turn.
            Primitive::Allocate {
                total,
                per_min,
                per_max,
            } => {
                let mut a = per_min.clone();
                let mut left = total - a.iter().sum::<u32>();
                while left > 0 {
                    for (i, x) in a.iter_mut().enumerate() {
                        if left > 0 && *x < per_max[i] {
                            *x += 1;
                            left -= 1;
                        }
                    }
                }
                Response::Allocate(a)
            }
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

const SWAMPS: [&str; 4] = ["Swamp", "Swamp", "Swamp", "Swamp"];

// CR 122.1b (2026-11-06): "A keyword counter on a permanent … causes that object to gain
// that keyword"; CR 613.1f: in layer 6. Two counters of a kind are one keyword; it lasts as
// long as one is there. The client sees it in the object's keywords.
#[test]
fn cr_122_1b_a_flying_counter_gives_flying() {
    let give = spell(
        "Test Wing Gift",
        "PutCounter | ValidTgts$ Creature | CounterType$ Flying | CounterNum$ 1",
        "Put a flying counter on target creature.",
    );
    let mut sc = scenario(&[&give]);
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.cards(P0, Zone::Hand, &["Test Wing Gift", "Test Wing Gift"]);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    assert!(!has(&s.st, b, Keyword::Flying));
    s.cast("Test Wing Gift").target_object(b).pay().pass_all();
    assert!(has(&s.st, b, Keyword::Flying));
    for seat in [P0, P1] {
        let v = player_view(&s.st, seat);
        let o = v.battlefield.iter().find(|o| o.id == b).unwrap();
        assert!(o.keywords.contains(&Keyword::Flying), "{seat:?}");
        assert_eq!(o.counters, vec![(flying(), 1)]);
    }
    s.cast("Test Wing Gift").target_object(b).pay().pass_all();
    assert_eq!(s.st.object(b).counters_of(flying()), 2);
    let kws = engine_core::layers::chars(&s.st, b).keywords;
    assert_eq!(kws.iter().filter(|k| **k == Keyword::Flying).count(), 1);
    let remove = |st: &mut GameState| {
        execute(
            st,
            GameAction::RemoveCounters {
                object: b,
                kind: flying(),
                n: 1,
            },
        );
    };
    let mut st = s.st.clone();
    remove(&mut st);
    assert!(has(&st, b, Keyword::Flying), "one is left");
    remove(&mut st);
    assert!(!has(&st, b, Keyword::Flying), "none is left");
    // The opponent's events say what was put.
    let mut view = EventView::new(&st0, Seat::Player(P1));
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e, Event::CountersPut { object, kind, n: 1 } if *object == b && *kind == flying()
    )));
}

// CR 613.1f / 613.3 / 613.7c: keyword counters and "loses all abilities" are in layer 6,
// in timestamp order; a counter's timestamp is when it was put on. Counter then loss: no
// flying. Loss then counter: flying.
#[test]
fn cr_613_7c_a_keyword_counter_and_losing_all_abilities() {
    let give = spell(
        "Test Wing Gift",
        "PutCounter | ValidTgts$ Creature | CounterType$ Flying | CounterNum$ 1",
        "Put a flying counter on target creature.",
    );
    let blank = spell(
        "Test Blankness",
        "Animate | ValidTgts$ Creature | RemoveAllAbilities$ True",
        "Until end of turn, target creature loses all abilities.",
    );
    for counter_first in [true, false] {
        let mut sc = scenario(&[&give, &blank]);
        let b = sc.card(P1, Zone::Battlefield, "Test Bear");
        sc.cards(P0, Zone::Battlefield, &SWAMPS);
        sc.cards(P0, Zone::Hand, &["Test Wing Gift", "Test Blankness"]);
        let mut s = Script::new(sc.build());
        let order = if counter_first {
            ["Test Wing Gift", "Test Blankness"]
        } else {
            ["Test Blankness", "Test Wing Gift"]
        };
        for name in order {
            s.cast(name).target_object(b).pay().pass_all();
        }
        assert_eq!(
            has(&s.st, b, Keyword::Flying),
            !counter_first,
            "counter first: {counter_first}"
        );
    }
}

// CR 122.1c: "If this permanent would be destroyed as the result of an effect, instead
// remove a shield counter from it" and "If damage would be dealt to this permanent, prevent
// that damage and remove a shield counter from it." CR 701.8b, 704.5f: sacrifice, exile and
// toughness 0 are not destruction or damage.
#[test]
fn cr_122_1c_a_shield_counter() {
    let kill = spell(
        "Test Doomfall",
        "Destroy | ValidTgts$ Creature",
        "Destroy target creature.",
    );
    let zap = spell(
        "Test Zap",
        "DealDamage | ValidTgts$ Any | NumDmg$ 3",
        "Test Zap deals 3 damage to any target.",
    );
    let sac = spell(
        "Test Offering",
        "Sacrifice | ValidTgts$ Player | SacValid$ Creature",
        "Target player sacrifices a creature.",
    );
    let exile = spell(
        "Test Banish",
        "ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile",
        "Exile target creature.",
    );
    let shrink = spell(
        "Test Wilting",
        "Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ -2",
        "Target creature gets -2/-2 until end of turn.",
    );
    let cards = [&kill, &zap, &sac, &exile, &shrink];
    let play = |name: &str| {
        let mut sc = scenario(&cards.map(|c| c.as_str()));
        let b = sc.card(P1, Zone::Battlefield, "Test Bear");
        sc.cards(P0, Zone::Battlefield, &SWAMPS);
        sc.card(P0, Zone::Hand, name);
        let st0 = with(sc.build(), b, CounterKind::SHIELD, 1);
        let mut s = Script::new(st0.clone());
        s.cast(name);
        if name == "Test Offering" {
            s.target_player(P1);
        } else {
            s.target_object(b);
        }
        s.pay().pass_all();
        drive_until(&mut s, |s| {
            s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
        });
        (s, b, st0)
    };
    // Destroyed by an effect: the counter instead.
    let (s, b, st0) = play("Test Doomfall");
    assert!(s.st.zones.battlefield.contains(&b));
    assert_eq!(s.st.object(b).counters_of(CounterKind::SHIELD), 0);
    let mut view = EventView::new(&st0, Seat::Player(P0));
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e,
        Event::CounterInstead { object, instead_of: Instead::Destroyed, .. } if *object == b
    )));
    // Damage (lethal, too): prevented, the counter removed.
    let (s, b, _) = play("Test Zap");
    assert!(s.st.zones.battlefield.contains(&b));
    assert_eq!(s.st.object(b).damage_marked, 0);
    assert_eq!(s.st.object(b).counters_of(CounterKind::SHIELD), 0);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::CounterInstead { object, instead_of: Instead::Damage { amount: 3, .. }, .. } if *object == b
    )));
    // Sacrifice, exile, toughness 0: no help.
    for name in ["Test Offering", "Test Banish", "Test Wilting"] {
        let (s, b, _) = play(name);
        assert!(!s.st.zones.battlefield.contains(&b), "{name}");
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::CounterInstead { .. })),
            "{name}"
        );
    }
}

// CR 122.1c with 704.5h: deathtouch damage is damage — prevented, so nothing is destroyed;
// combat damage from two blockers at once is prevented by the one effect the counters make,
// which removes one counter.
#[test]
fn cr_122_1c_shield_against_deathtouch_and_two_blockers() {
    let viper = card(
        "Test Viper",
        "B",
        "Creature Snake",
        "PT:1/1\nK:Deathtouch",
        "Deathtouch",
    );
    let mut sc = scenario(&[&viper]);
    let a = sc.card(P0, Zone::Battlefield, "Test Bear");
    let v = sc.card(P1, Zone::Battlefield, "Test Viper");
    let b2 = sc.card(P1, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(with(sc.build(), a, CounterKind::SHIELD, 2));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == a && *defender == P1)
    });
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    for blocker in [v, b2] {
        if s.kind() != ChoiceKind::DeclareBlockers {
            break;
        }
        s.pick("block", |_, o| {
            matches!(o, OptionDesc::Block { blocker: x, attacker } if *x == blocker && *attacker == a)
        });
    }
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert!(s.st.zones.battlefield.contains(&a), "nothing was dealt");
    assert_eq!(s.st.object(a).damage_marked, 0);
    assert_eq!(
        s.st.object(a).counters_of(CounterKind::SHIELD),
        1,
        "one counter for the one event"
    );
}

// CR 616.1e: a shield counter and a regeneration shield both replace the destruction; the
// controller chooses. CR 614.17c / 702.12b: an indestructible permanent's destruction can't
// happen, so its shield counter stays.
#[test]
fn cr_616_1_shield_counter_or_regeneration() {
    let kill = spell(
        "Test Doomfall",
        "Destroy | ValidTgts$ Creature",
        "Destroy target creature.",
    );
    let regen = spell(
        "Test Mend",
        "Regenerate | ValidTgts$ Creature",
        "Regenerate target creature.",
    );
    let mut sc = scenario(&[&kill, &regen]);
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.cards(P0, Zone::Hand, &["Test Mend", "Test Doomfall"]);
    let mut s = Script::new(with(sc.build(), b, CounterKind::SHIELD, 1));
    s.cast("Test Mend").target_object(b).pay().pass_all();
    s.cast("Test Doomfall").target_object(b).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), P1);
    assert!(s.options().contains(&OptionDesc::CounterRule {
        object: b,
        kind: CounterKind::SHIELD
    }));
    assert!(
        s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Shield { .. }))
    );
    s.pick("the shield counter", |_, o| {
        matches!(o, OptionDesc::CounterRule { .. })
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert!(s.st.zones.battlefield.contains(&b));
    assert_eq!(s.st.object(b).counters_of(CounterKind::SHIELD), 0);
    assert!(
        !s.st.object(b).tapped,
        "not regenerated: the shield is still there"
    );
    assert_eq!(s.st.shields.iter().filter(|x| x.regenerate).count(), 1);
    // Indestructible.
    let hard = card(
        "Test Stone Bear",
        "2 G",
        "Creature Bear",
        "PT:2/2\nK:Indestructible",
        "Indestructible",
    );
    let mut sc = scenario(&[&kill, &hard]);
    let h = sc.card(P1, Zone::Battlefield, "Test Stone Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.card(P0, Zone::Hand, "Test Doomfall");
    let mut s = Script::new(with(sc.build(), h, CounterKind::SHIELD, 1));
    s.cast("Test Doomfall").target_object(h).pay().pass_all();
    assert_eq!(s.st.object(h).counters_of(CounterKind::SHIELD), 1);
}

// CR 122.1d: "If a permanent with a stun counter on it would become untapped, instead
// remove a stun counter from it" — in the untap step (502.3) and by an effect; two counters
// keep it tapped twice. CR 701.26b: an untapped permanent doesn't become untapped, so a
// stun counter on one stays until it is tapped and would untap.
#[test]
fn cr_122_1d_stun_counters() {
    let wake = spell(
        "Test Wake",
        "Untap | ValidTgts$ Creature",
        "Untap target creature.",
    );
    let mut sc = scenario(&[&wake]);
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.tapped(b);
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.card(P0, Zone::Hand, "Test Wake");
    let st0 = with(sc.build(), b, CounterKind::STUN, 2);
    let mut s = Script::new(st0.clone());
    // By an effect.
    s.cast("Test Wake").target_object(b).pay().pass_all();
    assert!(s.st.object(b).tapped);
    assert_eq!(s.st.object(b).counters_of(CounterKind::STUN), 1);
    // In its controller's untap step.
    drive_until(&mut s, |s| {
        s.st.turn.active == P1 && s.st.turn.step == Step::Upkeep
    });
    assert!(s.st.object(b).tapped);
    assert_eq!(s.st.object(b).counters_of(CounterKind::STUN), 0);
    let mut view = EventView::new(&st0, Seat::Player(P0));
    let seen = view.redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::CounterInstead { object, instead_of: Instead::Untap(TapCause::UntapStep), .. } if *object == b
    )));
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::CounterInstead { object, instead_of: Instead::Untap(TapCause::Effect), .. } if *object == b
    )));
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, Event::Untapped { object, .. } if *object == b))
    );
    // On an untapped permanent it waits.
    let mut sc = scenario(&[]);
    let b = sc.card(P0, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(with(sc.build(), b, CounterKind::STUN, 1));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    assert_eq!(s.st.object(b).counters_of(CounterKind::STUN), 1);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == b && *defender == P1)
    });
    assert!(s.st.object(b).tapped);
    drive_until(&mut s, |s| {
        s.st.turn.active == P0 && s.st.turn.step == Step::Upkeep && s.st.turn.turn_number > 1
    });
    assert!(s.st.object(b).tapped, "stunned in its untap step");
    assert_eq!(s.st.object(b).counters_of(CounterKind::STUN), 0);
}

// CR 122.1h: "If this permanent would be put into a graveyard from the battlefield, exile it
// instead."
#[test]
fn cr_122_1h_a_finality_counter() {
    let kill = spell(
        "Test Doomfall",
        "Destroy | ValidTgts$ Creature",
        "Destroy target creature.",
    );
    let mut sc = scenario(&[&kill]);
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.card(P0, Zone::Hand, "Test Doomfall");
    let mut s = Script::new(with(sc.build(), b, CounterKind::FINALITY, 1));
    s.cast("Test Doomfall").target_object(b).pay().pass_all();
    assert!(s.find(P1, Zone::Exile, "Test Bear").is_some());
    assert!(s.find(P1, Zone::Graveyard, "Test Bear").is_none());
}

// CR 701.34a: proliferate gives one more counter of each kind there — keyword, shield and
// stun counters too; CR 613.7c: the flying counters get a new timestamp.
#[test]
fn cr_701_34a_proliferate_over_rule_counters() {
    let spread = spell("Test Spread", "Proliferate", "Proliferate.");
    let mut sc = scenario(&[&spread]);
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.card(P0, Zone::Hand, "Test Spread");
    let mut st = sc.build();
    for k in [flying(), CounterKind::SHIELD, CounterKind::STUN] {
        st = with(st, b, k, 1);
    }
    let before = st.object(b).timestamp;
    let mut s = Script::new(st);
    s.cast("Test Spread").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.respond(Response::Pick(vec![0]));
    for k in [flying(), CounterKind::SHIELD, CounterKind::STUN] {
        assert_eq!(s.st.object(b).counters_of(k), 2, "{k:?}");
    }
    assert!(s.st.object(b).counter_stamps[&flying()] > before);
}

// CR 704.5h: a creature dealt damage by a deathtouch source is destroyed — infect damage too,
// though it puts -1/-1 counters instead of being marked (CR 120.3d). (A D-096 miss.)
#[test]
fn cr_704_5h_deathtouch_with_infect() {
    let both = card(
        "Test Blight Viper",
        "B",
        "Creature Snake",
        "PT:1/1\nK:Deathtouch\nK:Infect",
        "Deathtouch, infect",
    );
    let big = card("Test Big Bear", "3 G", "Creature Bear", "PT:5/5", "");
    let mut sc = scenario(&[&both, &big]);
    let v = sc.card(P0, Zone::Battlefield, "Test Blight Viper");
    let g = sc.card(P1, Zone::Battlefield, "Test Big Bear");
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == v && *defender == P1)
    });
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    s.pick("block", |_, o| {
        matches!(o, OptionDesc::Block { blocker, attacker } if *blocker == g && *attacker == v)
    });
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert!(s.find(P1, Zone::Graveyard, "Test Big Bear").is_some());
}

// The compiler: kinds named in `CounterTypes$` are put together; the instructions that put
// counters by a keyword action of their own stay blocked by name.
#[test]
fn compiled_and_blocked_shapes() {
    let both = spell(
        "Test Gift",
        "PutCounter | ValidTgts$ Creature | CounterTypes$ P1P1,Trample | CounterNum$ 1",
        "Put a +1/+1 counter and a trample counter on target creature.",
    );
    let mut sc = scenario(&[&both]);
    let b = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &SWAMPS);
    sc.card(P0, Zone::Hand, "Test Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Gift").target_object(b).pay().pass_all();
    assert_eq!(s.st.object(b).counters_of(CounterKind::PlusOne), 1);
    assert!(has(&s.st, b, Keyword::Trample));
    for (shape, blocker) in [
        // (Adapt and Support are built, D-118: Adapt only on a permanent. Bolster: D-2021.)
        ("PutCounter | Adapt$ 1", "PutCounter:Adapt on a spell"),
        ("PutCounter | Monstrosity$ 3", "PutCounter:Monstrosity"),
        (
            "PutCounter | ValidTgts$ Creature | CounterType$ Exalted | CounterNum$ 1",
            "counter:Exalted (keyword counter)",
        ),
    ] {
        let b = forge_test_blockers(&spell("Test Shape", shape, "Text."));
        assert!(b.iter().any(|x| x == blocker), "{shape}: {b:?}");
    }
}
