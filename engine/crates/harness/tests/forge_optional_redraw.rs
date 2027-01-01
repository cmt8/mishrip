//! D-663. Public opt-ins precede the simultaneous discards and APNAP draws.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test New Notebooks";
const TRY: &str = "Name:Test New Notebooks\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Discard | Mode$ Hand | Defined$ Player | Optional$ True | RememberDiscardingPlayers$ True | SubAbility$ Fill | SpellDescription$ Text.\n\
SVar:Fill:DB$ Draw | Defined$ Remembered | NumCards$ 2 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Each player may discard their hand and draw two cards.";
const LIMIT: &str = "Name:Test Small Notebook\nManaCost:1\nTypes:Artifact\n\
S:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[TRY, LIMIT], &[]),
        663,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Hand, NAME);
    sc
}
fn answer(s: &mut Script, player: PlayerId, yes: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, player));
    s.pick("redraw", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn later_players_know_the_choices_but_no_hand_is_discarded_until_everyone_decides() {
    let mut sc = scene();
    for p in [A, B, C] {
        sc.card(p, Hand, "Island");
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    answer(&mut s, B, true);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::MayChosen {
            player: B,
            yes: true,
            ..
        }
    )));
    answer(&mut s, C, false);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { .. } | Event::Drew { .. })),
        0
    );
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::MayChosen {
            player: C,
            yes: false,
            ..
        }
    )));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        let at = game.events.len();
        answer(game, A, true);
        let events: Vec<_> = game.events[at..]
            .iter()
            .filter_map(|e| match e {
                Event::Discarded { player, .. } => Some((false, *player)),
                Event::Drew { player, .. } => Some((true, *player)),
                _ => None,
            })
            .collect();
        assert_eq!(
            events,
            [
                (false, B),
                (false, A),
                (true, B),
                (true, B),
                (true, A),
                (true, A)
            ]
        );
        assert!(game.find(C, Hand, "Island").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&loaded.st));
}
#[test]
fn a_player_with_no_cards_can_accept_but_a_prohibited_draw_is_not_offered() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Small Notebook");
    sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert!(s.st.zones.hands[B.index()].is_empty());
    answer(&mut s, B, true);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
    assert!(s.find(A, Hand, "Island").is_some());
    assert!(s.st.zones.hands[C.index()].is_empty());
}
#[test]
fn reject_a_different_group_or_more_instructions() {
    for bad in [
        TRY.replace("Optional$ True", "Optional$ False"),
        TRY.replace("Defined$ Player", "Defined$ Opponent"),
        TRY.replace("Defined$ Remembered", "Defined$ You"),
        TRY.replace("NumCards$ 2", "NumCards$ X"),
        TRY.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Later",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2353. A variable draw for each participating commander deck.
const LEDGER: &str = "Name:Test Winter Ledger
ManaCost:0
Types:Sorcery
A:SP$ GenericChoice | TempRemember$ Chooser | ShowChoice$ ExceptSelf | Defined$ Player | Choices$ Join,Pass | SubAbility$ Process | SpellDescription$ Text.
SVar:Join:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Discard
SVar:Pass:DB$ Pump
SVar:Process:DB$ RepeatEach | RepeatPlayers$ Player.NotedForDiscard | RepeatSubAbility$ Toss | SubAbility$ End
SVar:Toss:DB$ Discard | Mode$ Hand | Defined$ Player.IsRemembered | SubAbility$ Refill
SVar:Refill:DB$ Draw | NumCards$ N | Defined$ Player.IsRemembered
SVar:End:DB$ Pump | Defined$ Player | ClearNotedCardsFor$ Discard
SVar:N:Count$ValidBattlefield,Command Card.IsCommander+RememberedPlayerOwn$GreatestCardManaCost
Oracle:Text.";
const SAGE: &str = "Name:Test Winter Sage\nManaCost:1\nTypes:Legendary Creature Wizard\nPT:1/1\nK:Partner\nOracle:Partner";
const WOLF: &str = "Name:Test Winter Wolf\nManaCost:3\nTypes:Legendary Creature Wolf\nPT:3/3\nK:Partner\nOracle:Partner";
const LEDGER_NAME: &str = "Test Winter Ledger";
fn ledger() -> Scenario {
    assert!(
        forge_test_blockers(LEDGER).is_empty(),
        "{:?}",
        forge_test_blockers(LEDGER)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LEDGER, LIMIT, SAGE, WOLF], &[]),
        2353,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.card(B, Hand, LEDGER_NAME);
    sc
}

#[test]
fn stolen_and_partner_commanders_set_separate_draw_counts_after_all_discards() {
    let mut sc = ledger();
    let wolf = sc.commander(B, Battlefield, "Test Winter Wolf");
    sc.st.objects.get_mut(&wolf).unwrap().controller = A;
    sc.commander(B, Command, "Test Winter Sage");
    sc.commander(A, Command, "Test Winter Sage");
    sc.commander(C, Command, "Test Winter Wolf");
    for p in [A, B, C] {
        sc.card(p, Hand, "Forest");
    }
    let mut s = Script::new(sc.build());
    let text =
        card_model::describe::rules_text(s.st.card_def(s.find(B, Hand, LEDGER_NAME).unwrap()))
            .join(" ");
    assert!(
        text.contains("greatest mana value of a commander they own"),
        "{text}"
    );
    s.cast(LEDGER_NAME).pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, false);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { .. } | Event::Drew { .. })),
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::MayChosen { .. })), 2);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        answer(game, A, true);
        let logs: Vec<_> = game
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Discarded { player, .. } => Some((false, *player)),
                Event::Drew { player, .. } => Some((true, *player)),
                _ => None,
            })
            .collect();
        assert_eq!(
            logs,
            [
                (false, B),
                (false, A),
                (true, B),
                (true, B),
                (true, B),
                (true, A)
            ]
        );
        assert!(game.find(C, Hand, "Forest").is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn the_draw_allowance_is_checked_for_each_player_and_empty_hands_can_join() {
    let mut sc = ledger();
    sc.card(B, Battlefield, "Test Small Notebook");
    sc.commander(A, Command, "Test Winter Sage");
    sc.commander(B, Command, "Test Winter Wolf");
    sc.commander(C, Command, "Test Winter Wolf");
    sc.card(C, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(LEDGER_NAME).pass_all();
    answer(&mut s, B, true);
    answer(&mut s, A, true);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[B.index()].len(), 3);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.find(C, Hand, "Forest").is_some());
}
#[test]
fn absent_commanders_and_commanders_in_hand_contribute_zero() {
    let mut sc = ledger();
    sc.commander(A, Hand, "Test Winter Wolf");
    sc.card(B, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(LEDGER_NAME).pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, false);
    answer(&mut s, A, true);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 2);
}

#[test]
fn commander_draw_uses_only_the_linked_participant_and_zones() {
    for bad in [
        LEDGER.replace("Defined$ Remembered", "Defined$ You"),
        LEDGER.replace("Player.NotedForDiscard", "Player"),
        LEDGER.replace("Player.IsRemembered", "Player"),
        LEDGER.replace("GreatestCardManaCost", "SumCardManaCost"),
        LEDGER.replace("RememberedPlayerOwn", "RememberedPlayerCtrl"),
        LEDGER.replace("Battlefield,Command", "Command"),
        LEDGER.replace("DB$ Pump\n", "DB$ Pump | NumAtt$ 1\n"),
        LEDGER.replace("ClearNotedCardsFor$ Discard", "ClearNotedCardsFor$ Draw"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
