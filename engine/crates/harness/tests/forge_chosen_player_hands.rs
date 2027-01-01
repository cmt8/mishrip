//! D-1409. Any number of targets, each checked as the ability resolves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Dusty Archive\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Forget | TriggerDescription$ Text.\n\
SVar:Forget:DB$ Discard | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | Mode$ TgtChoose | NumCards$ 1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Legendary | TriggerZones$ Battlefield | Execute$ Bury | TriggerDescription$ Text.\n\
SVar:Bury:DB$ Mill | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | NumCards$ 1 | SubAbility$ Lose\n\
SVar:Lose:DB$ LoseLife | Defined$ Targeted | LifeAmount$ 2\n\
SVar:Seats:PlayerCountPlayers$Amount\nOracle:Text.";
const OWL: &str = "Name:Test Royal Owl\nManaCost:0\nTypes:Legendary Creature Bird\nPT:1/2\nOracle:";
const HIDE: &str = "Name:Test Shelter\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn setup(discard: bool, players: &[PlayerId]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, OWL, HIDE], &[]),
        1409,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        if p != C {
            sc.library(p, "Forest", 5);
        }
        sc.cards(p, Hand, &["Swamp", "Island"]);
    }
    sc.card(B, Hand, "Test Shelter");
    let id = sc.card(
        A,
        if discard { Hand } else { Battlefield },
        "Test Dusty Archive",
    );
    if !discard {
        sc.card(A, Hand, "Test Royal Owl");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert_eq!(
        text.matches("any number of target players").count(),
        2,
        "{text}"
    );
    assert!(
        text.contains("each discard a card") && text.contains("each of those players loses 2 life"),
        "{text}"
    );
    s.cast(if discard {
        "Test Dusty Archive"
    } else {
        "Test Royal Owl"
    })
    .pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let picks = players
        .iter()
        .map(|&p| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Player(p),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn discard_choices_stay_private_until_the_last_player_decides() {
    let mut s = setup(true, &[C, B, A]);
    s.pass_all();
    for p in [A, B] {
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, p));
        s.respond(Response::Pick(vec![1]));
    }
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, C));
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert!(s.st.zones.graveyards.iter().all(Vec::is_empty));
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Graveyard, "Island").is_some());
        assert!(g.find(B, Graveyard, "Island").is_some());
        assert!(g.find(C, Graveyard, "Swamp").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn each_instruction_uses_the_same_legal_group_even_if_one_cannot_mill() {
    let mut s = setup(false, &[A, B, C]);
    s.pass().cast("Test Shelter").pass_all().pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [38, 40, 38]);
    assert_eq!(
        [A, B, C].map(|p| s.st.zones.list(Graveyard, p).len()),
        [1, 0, 0]
    );
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_targets_resolves_but_losing_every_target_does_not() {
    for discard in [true, false] {
        for hide in [true, false] {
            let mut s = setup(discard, if hide { &[B] } else { &[] });
            if hide {
                s.pass().cast("Test Shelter").pass_all();
            }
            s.pass_all();
            assert!(s.st.stack.is_empty());
            assert_eq!(
                s.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(hide)
            );
            assert_eq!([A, B, C].map(|p| s.st.player(p).life), [40; 3]);
            assert!(s.st.zones.graveyards.iter().all(Vec::is_empty));
        }
    }
}
#[test]
fn other_group_references_and_nonstandard_discard_choices_remain_blocked() {
    for bad in [
        WATCH.replace("Mode$ TgtChoose", "Mode$ Random"),
        WATCH.replace("PlayerCountPlayers", "PlayerCountOpponents"),
        WATCH.replace("Defined$ Targeted", "Defined$ TriggeredPlayer"),
        WATCH.replace(
            "LifeAmount$ 2",
            "LifeAmount$ 2 | SubAbility$ Extra\nSVar:Extra:DB$ Draw | Defined$ Targeted",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1469. Loyalty payment and the group of draws are separate.
const GUIDE: &str = r#"Name:Test River Guide
ManaCost:2 U
Types:Legendary Planeswalker Jace
Loyalty:4
A:AB$ Draw | Cost$ SubCounter<2/LOYALTY> | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | NumCards$ 2 | Planeswalker$ True | Ultimate$ True | SpellDescription$ Text.
SVar:Seats:PlayerCountPlayers$Amount
Oracle:[-2]: Any number of target players each draw two cards."#;

#[test]
fn each_remaining_player_finishes_drawing_in_turn_order() {
    for (active, players, hide, expected) in [
        (A, vec![C, B, A], false, vec![A, A, B, B, C, C]),
        (C, vec![A, C, B], false, vec![C, C, A, A, B, B]),
        (A, vec![B, C, A], true, vec![A, A, C, C]),
        (A, vec![B], true, vec![]),
        (A, vec![], false, vec![]),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[GUIDE, HIDE], &[]),
            1469,
        );
        sc.turn(active, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 8);
        }
        sc.card(B, Hand, "Test Shelter");
        let id = sc.card(active, Battlefield, "Test River Guide");
        sc.counters(id, card_model::CounterKind::LOYALTY, 4);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.to_lowercase()
                .contains("any number of target players each draw"),
            "{text}"
        );
        s.activate("Test River Guide");
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
        let choices = players
            .iter()
            .map(|&p| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Player(p),
                        }
                    })
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(choices));
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::LOYALTY),
            2
        );
        if hide {
            s.pass().cast("Test Shelter").pass_all();
        }
        let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut again] {
            g.pass_all();
            let drew = g
                .events
                .iter()
                .filter_map(|e| {
                    if let Event::Drew { player, .. } = e {
                        Some(*player)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(drew, expected);
            assert_eq!(
                g.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(hide && players.len() == 1)
            );
        }
        assert_eq!(s.st.state_hash(), again.st.state_hash());
    }
}

#[test]
fn draw_needs_a_fixed_count_and_an_independent_group() {
    for bad in [
        GUIDE
            .replace("NumCards$ 2", "NumCards$ X")
            .replace("SVar:Seats:", "SVar:X:Count$YourHand\nSVar:Seats:"),
        GUIDE.replace(
            "SpellDescription$ Text.",
            "SpellDescription$ Text. | SubAbility$ Also\nSVar:Also:DB$ Draw | Defined$ Targeted",
        ),
        GUIDE.replace("PlayerCountPlayers", "PlayerCountOpponents"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1529. A simultaneous discard precedes the draws, and the
// caster's draw is an instruction outside the chosen group.
const REFILL: &str = r#"Name:Test Fresh Hands
ManaCost:0
Types:Instant
A:SP$ Discard | ValidTgts$ Opponent | TargetMin$ 0 | TargetMax$ Seats | Mode$ Hand | SpellDescription$ Text. | SubAbility$ Refill
SVar:Refill:DB$ Draw | Defined$ Targeted | NumCards$ 7 | SubAbility$ Cantrip
SVar:Cantrip:DB$ Draw | SpellDescription$ Draw a card.
SVar:Seats:PlayerCountPlayers$Amount
Oracle:Any number of target opponents each discard their hands, then draw seven cards.\nDraw a card."#;

fn cast_refill(choices: &[PlayerId], hide: bool, empty: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[REFILL, HIDE], &[]),
        1529,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Hand, "Test Shelter");
    sc.card(B, Hand, "Forest");
    if !empty {
        sc.card(C, Hand, "Forest");
    }
    let id = sc.card(A, Hand, "Test Fresh Hands");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.to_lowercase().contains("any number of target opponents each discard their hands, then draw seven cards. draw a card"),"{text}");
    s.cast("Test Fresh Hands");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(A)
    }));
    let picks = choices
        .iter()
        .map(|&p| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Player(p),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
    if hide {
        s.pass().cast("Test Shelter").pass_all();
    }
    s
}

#[test]
fn cr_121_2c_all_discards_then_each_players_draws_then_the_caster() {
    for (players, hide, empty, discarded, drawers) in [
        (vec![C, B], false, false, vec![B, B, C], vec![B, C]),
        (vec![B, C], true, false, vec![C], vec![C]),
        (vec![C], false, true, vec![], vec![C]),
        (vec![], false, false, vec![], vec![]),
        (vec![B], true, false, vec![], vec![]),
    ] {
        let fizzle = hide && players == [B];
        let mut s = cast_refill(&players, hide, empty);
        let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mut expected = discarded
            .into_iter()
            .map(|p| (false, p))
            .collect::<Vec<_>>();
        for p in drawers {
            expected.extend([(true, p); 7]);
        }
        if !fizzle {
            expected.push((true, A));
        }
        for g in [&mut s, &mut again] {
            g.pass_all().keep_graveyard_order();
            let actual = g
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Discarded { player, .. } => Some((false, *player)),
                    Event::Drew { player, .. } => Some((true, *player)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{players:?} hide {hide} empty {empty}");
            assert_eq!(
                g.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(fizzle)
            );
        }
        assert_eq!(s.st.state_hash(), again.st.state_hash());
    }
}

#[test]
fn other_redraw_groups_conditions_and_continuations_stay_blocked() {
    assert!(
        forge_test_blockers(REFILL).is_empty(),
        "{:?}",
        forge_test_blockers(REFILL)
    );
    for (from, to) in [
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("PlayerCountPlayers$Amount", "Count$Valid Creature"),
        ("Defined$ Targeted", "Defined$ You"),
        ("NumCards$ 7", "NumCards$ X"),
        ("Mode$ Hand", "Mode$ Hand | ValidCards$ Creature"),
        ("Cantrip:DB$ Draw", "Cantrip:DB$ Draw | Defined$ Targeted"),
        ("Cantrip:DB$ Draw", "Cantrip:DB$ Draw | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&REFILL.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
