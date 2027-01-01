//! D-1221. See docs/rules-notes/d1221-reveal-companion.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, GameState, OptionDesc, PlayerId, Response, SetupError,
    client::{EventView, HIDDEN, Seat},
    new_game_with_companions, new_game_with_partners, player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script, text,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRIEND: &str = "Test Field Companion";
const GUEST: &str = "Name:Test Field Companion\nManaCost:1 G\nTypes:Legendary Creature Cat\nPT:2/2\nK:Companion:Card.cmcM20:Text.\nOracle:Text.";
const LEADER: &str =
    "Name:Test Green Guide\nManaCost:1 G\nTypes:Legendary Creature Human\nPT:2/3\nOracle:";
const INSTANT: &str =
    "Name:Test Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const WELL: &str = "Name:Test Narrow Well\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";

fn full(registered: bool) -> GameState {
    let c = forge_test_catalog(&[GUEST, LEADER], &[]);
    let guest = c.find(FRIEND);
    let decks = vec![vec![c.find("Forest").unwrap(); 99]; 2];
    let commanders = [c.find("Test Green Guide"); 2];
    let old = || {
        new_game_with_partners(
            GameConfig::commander(2),
            c.clone(),
            &decks,
            &commanders,
            &[],
            1221,
        )
        .unwrap()
    };
    let new = new_game_with_companions(
        GameConfig::commander(2),
        c.clone(),
        &decks,
        &commanders,
        &[],
        &[if registered { guest } else { None }; 2],
        1221,
    )
    .unwrap();
    if !registered {
        assert_eq!(save_json(&old()), save_json(&new));
        let a = Script::new(old());
        let b = Script::new(new.clone());
        assert_eq!(a.events, b.events);
        assert_eq!(a.next, b.next);
    }
    new
}

#[test]
fn cr_103_2b_private_choices_before_commanders_and_shuffle() {
    let st = full(true);
    let mut spectator = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.pick("first", |_, o| *o == OptionDesc::Player { player: B });
    assert_eq!(s.kind(), ChoiceKind::ChooseCompanion);
    assert_eq!(s.who(), B);
    assert!(s.st.zones.command.is_empty() && s.st.commanders.is_empty());
    assert_eq!(s.st.zones.libraries[0].len(), 100);
    assert!(player_view(&s.st, A).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).companions.is_empty());
    assert!(text::option_line(&player_view(&s.st, B), &s.options()[0]).contains(FRIEND));
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![3])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let cut = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("confirm", |_, o| {
            matches!(o, OptionDesc::RevealCompanion { .. })
        });
        assert_eq!(g.who(), A);
        assert_eq!(g.kind(), ChoiceKind::ChooseCompanion);
        let public = seat_view(&g.st, Seat::Spectator);
        assert_eq!(public.companions.len(), 1);
        assert_eq!(public.companions[0].owner, B);
        assert_eq!(public.companions[0].name, FRIEND);
        assert!(g.st.zones.command.is_empty());
        g.pick("decline", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.kind(), ChoiceKind::Mulligan);
        assert_eq!(g.st.zones.command.len(), 2);
        assert_eq!(g.st.zones.libraries[0].len(), 92);
        assert_eq!(g.st.zones.hands[0].len(), 7);
        assert_eq!(g.st.objects.len(), 200);
        assert_eq!(g.st.companions.len(), 1);
        assert!(!g.st.companions.contains_key(&A));
    }
    assert_eq!(&s.events[cut..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    let shown = spectator.redact(&s.events);
    let revealed = shown
        .iter()
        .position(|e| matches!(e, Event::CompanionRevealed { player: B, .. }))
        .unwrap();
    let command = shown
        .iter()
        .position(|e| matches!(e, Event::CommanderSetAside { .. }))
        .unwrap();
    let shuffled = shown
        .iter()
        .position(|e| matches!(e, Event::Shuffled { .. }))
        .unwrap();
    assert!(revealed < command && command < shuffled);
    assert!(
        !shown
            .iter()
            .any(|e| matches!(e, Event::CompanionRevealed { player: A, .. }))
    );
    assert!(
        shown.iter().any(
            |e| matches!(e,Event::Identified{object,..} if s.st.zones.command.contains(object))
        )
    );
}

#[test]
fn cr_103_2_no_slot_means_unchanged_choices_and_logs() {
    let mut s = Script::new(full(false));
    s.pick("first", |_, o| *o == OptionDesc::Player { player: A });
    assert_eq!(s.kind(), ChoiceKind::Mulligan);
    assert!(!save_json(&s.st).contains("\"companions\":"));
    assert!(!s.events.iter().any(|e| matches!(
        e,
        Event::CompanionRevealed { .. } | Event::CommanderSetAside { .. }
    )));
}

#[test]
fn cr_903_11a_constructor_checks_decks_without_trusting_callers() {
    let c = forge_test_catalog(&[GUEST, LEADER], &[]);
    let guest = c.find(FRIEND).unwrap();
    let guide = c.find("Test Green Guide").unwrap();
    let forests = vec![c.find("Forest").unwrap(); 99];
    for (cmd, slot, n) in [(guest, guest, 99), (guide, guide, 99), (guide, guest, 98)] {
        assert!(matches!(
            new_game_with_companions(
                GameConfig::commander(2),
                c.clone(),
                &[forests[..n].to_vec(), forests.clone()],
                &[Some(cmd), Some(guide)],
                &[],
                &[Some(slot)],
                1221
            ),
            Err(SetupError::InvalidCompanion { player: A, .. })
        ));
    }
}

fn scene(n: usize, step: Step, active: PlayerId, owned: bool) -> GameState {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUEST, INSTANT, WELL], &[]),
        1221,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Breeze");
    sc.card(A, Battlefield, "Test Narrow Well");
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    if owned {
        sc.card(A, Graveyard, FRIEND);
    }
    let mut st = sc.build();
    st.companions.insert(A, st.catalog.find(FRIEND).unwrap());
    st
}

fn available(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::TakeCompanion { .. }))
}

#[test]
fn cr_116_2g_pay_without_casting_then_cast_normally_and_hide_the_hand_id() {
    let st = scene(5, Step::PrecombatMain, A, false);
    let mut other = EventView::new(&st, Seat::Player(B));
    let mut owner = EventView::new(&st, Seat::Player(A));
    let mut s = Script::new(st);
    s.cast("Test Breeze");
    assert!(!available(&s));
    s.pass_all();
    assert!(available(&s));
    let before = s.events.len();
    s.pick("take", |_, o| matches!(o, OptionDesc::TakeCompanion { .. }));
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let cut = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert_eq!(g.who(), A);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        assert!(g.st.companions.is_empty());
        assert!(g.find(A, Hand, FRIEND).is_some());
        assert!(!available(g));
        g.cast(FRIEND).pay().pass_all();
        assert!(g.find(A, Battlefield, FRIEND).is_some());
    }
    assert_eq!(&s.events[cut..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    let take = s
        .events
        .iter()
        .position(|e| matches!(e, Event::CompanionToHand { player: A, .. }))
        .unwrap();
    let action = &s.events[before..=take];
    assert!(action.iter().any(|e| matches!(
        e,
        Event::ManaPaid {
            player: A,
            amount: 3,
            ..
        }
    )));
    assert!(
        !action
            .iter()
            .any(|e| matches!(e, Event::SpellCast { .. } | Event::Drew { .. }))
    );
    let visible = owner.redact(&s.events);
    let public = other.redact(&s.events);
    assert!(
        visible
            .iter()
            .any(|e| matches!(e,Event::CompanionToHand{object,..} if *object!=HIDDEN))
    );
    assert!(
        public
            .iter()
            .any(|e| matches!(e, Event::CompanionToHand { object: HIDDEN, .. }))
    );
    assert!(public.iter().any(|e| matches!(
        e,
        Event::MovedUnseen {
            old: HIDDEN,
            from: Hand,
            to: Stack,
            ..
        }
    )));
    assert!(
        public.iter().any(
            |e| matches!(e,Event::Identified{card,..} if Some(*card)==s.st.catalog.find(FRIEND))
        )
    );
}

#[test]
fn cr_116_2g_exact_timing_restrictions_and_cost() {
    for (mana, step, active, owned, expected) in [
        (3, Step::PostcombatMain, A, false, true),
        (2, Step::PrecombatMain, A, false, false),
        (4, Step::Upkeep, A, false, false),
        (4, Step::PrecombatMain, B, false, false),
        (4, Step::PrecombatMain, A, true, false),
    ] {
        let mut s = Script::new(scene(mana, step, active, owned));
        if active != A {
            s.pass();
        }
        assert_eq!(s.who(), A);
        assert_eq!(available(&s), expected);
    }
}

#[test]
fn reject_unknown_or_multiple_requirements() {
    for bad in [
        GUEST.replace("Card.cmcM20", "Card.cmcM30"),
        GUEST.replace("Card.cmcM20", "Special:UniqueNamesWithLands"),
        GUEST.replace("Card.cmcM20", "Special:DeckSizePlus10"),
        GUEST.replace("Card.cmcM20", "Card.cmcM20:extra"),
        GUEST.replace("Oracle:", "K:Companion:Card.cmcM20:Again.\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_702_139_constructed_registration_through_a_third_land_drop() {
    let guest = GUEST.replace("Card.cmcM20", "Special:DeckSizePlus20");
    let c = forge_test_catalog(&[&guest], &[]);
    let slot = c.find(FRIEND);
    let decks = [
        vec![c.find("Forest").unwrap(); 80],
        vec![c.find("Forest").unwrap(); 60],
    ];
    let mut s = Script::new(
        new_game_with_companions(
            GameConfig::constructed_1v1(),
            c,
            &decks,
            &[],
            &[],
            &[slot],
            1221,
        )
        .unwrap(),
    );
    s.pick("first", |_, o| *o == OptionDesc::Player { player: A });
    s.pick("accept", |_, o| {
        matches!(o, OptionDesc::RevealCompanion { .. })
    });
    assert_eq!(s.kind(), ChoiceKind::Mulligan);
    assert_eq!(s.st.zones.libraries[0].len(), 73);
    let mut lands = 0;
    for _ in 0..250 {
        match s.kind() {
            ChoiceKind::Mulligan => {
                s.pick("keep", |_, o| *o == OptionDesc::Keep);
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority if available(&s) => {
                assert_eq!(lands, 3);
                s.pick("take", |_, o| matches!(o, OptionDesc::TakeCompanion { .. }))
                    .pay();
                assert!(s.find(A, Hand, FRIEND).is_some());
                assert!(!s.can_cast(FRIEND));
                return;
            }
            ChoiceKind::Priority if s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })) => {
                s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
                if s.st.turn.active == A {
                    lands += 1;
                }
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            _ => panic!("{:?}", s.decision()),
        }
    }
    panic!("never offered companion");
}
