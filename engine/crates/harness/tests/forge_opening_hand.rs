//! D-325. Invented scripts. See docs/rules-notes/d325-opening-hand.md.
use card_model::{Color, CounterKind};
use engine_core::client::{EventView, Seat, object_ids};
use engine_core::hash::stable_hash;
use engine_core::mana::ManaType::{self, Colorless, Red};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers, new_game,
    player_view, seat_view, step,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DAWN: &str = "Test Dawn";
const MINE: &str = "Test Opening Mine";
const COLOR: &str = "Test First Color";
const START: &str = "Name:Test Dawn\nManaCost:2 G\nTypes:Enchantment\n\
    K:MayEffectFromOpeningHand:Start\n\
    SVar:Start:DB$ ChangeZone | Defined$ Self | Origin$ Hand | Destination$ Battlefield | SpellDescription$ Text.\n\
    S:Mode$ Continuous | Affected$ Permanent.nonLand+YouCtrl | SetColor$ All | Description$ Text.\nOracle:Text.";
const CHOOSE: &str = "Name:Test First Color\nManaCost:U\nTypes:Enchantment\n\
    K:MayEffectFromOpeningHand:First\n\
    SVar:First:DB$ ChangeZone | Defined$ Self | Origin$ Hand | Destination$ Battlefield | SpellDescription$ Text.\n\
    K:ETBReplacement:Other:Type\nSVar:Type:DB$ ChooseType | Type$ Creature | SpellDescription$ Text.\n\
    S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ ChosenType | Description$ Text.\nOracle:As this enters, choose a creature type. Creatures you control are the chosen type.";
const LAND: &str = "Name:Test Opening Mine\nManaCost:no cost\nTypes:Land\n\
    K:MayEffectFromOpeningHand:Begin:!PlayFirst\n\
    SVar:Begin:DB$ ChangeZone | Origin$ Hand | Defined$ Self | Destination$ Battlefield | SubAbility$ Add\n\
    SVar:Add:DB$ PutCounter | Defined$ Self | CounterNum$ 1 | CounterType$ CHARGE | SubAbility$ Pay\n\
    SVar:Pay:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True\n\
    A:AB$ Mana | Cost$ T | Produced$ C | ConditionCheckSVar$ Left | ConditionSVarCompare$ EQ0 | SubAbility$ Colors | SpellDescription$ Text.\n\
    SVar:Colors:DB$ Mana | Produced$ Any | ConditionCheckSVar$ Left | ConditionSVarCompare$ GE1\n\
    SVar:Left:Count$CardCounters.CHARGE\nOracle:Text.";

fn setup(hands: &[&[&str]], first: PlayerId) -> Script {
    let cat = forge_test_catalog(&[START, LAND, CHOOSE], &[]);
    let mut cfg = GameConfig::free_for_all(hands.len() as u8);
    cfg.starting_hand_size = hands[0].len() as u32;
    let decks: Vec<Vec<_>> = hands
        .iter()
        .map(|names| {
            assert_eq!(names.len(), hands[0].len());
            names.iter().map(|name| cat.find(name).unwrap()).collect()
        })
        .collect();
    let mut s = Script::new(new_game(cfg, cat, &decks, 325).unwrap());
    s.pick("first", |_, o| *o == OptionDesc::Player { player: first });
    s
}

fn keep(s: &mut Script) {
    while s.kind() == ChoiceKind::Mulligan {
        s.pick("keep", |_, o| *o == OptionDesc::Keep);
    }
    assert_eq!(s.kind(), ChoiceKind::OpeningHand);
}

fn done(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::OpeningHand);
    s.pick("finish", |_, o| *o == OptionDesc::Decline);
}

fn choose(s: &mut Script, name: &str) {
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

fn yields(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_103_6_starting_seat_first_multiple_actions_in_any_order_then_next_seat() {
    let mut s = setup(
        &[
            &["Island", "Forest", DAWN],
            &[DAWN, MINE, COLOR],
            &["Forest"; 3],
        ],
        B,
    );
    keep(&mut s);
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.st.turn.turn_number, 0);
    choose(&mut s, COLOR);
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![0]));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OpeningHand));
    choose(&mut s, DAWN);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    let color = s.find(B, Battlefield, COLOR).unwrap();
    assert!(!s.st.object(color).chosen.is_empty());
    let card = s.st.catalog.get(s.st.catalog.find(COLOR).unwrap());
    let text = card_model::describe::rules_text(card).join(" ");
    assert!(text.contains("creature spells you control"), "{text}");
    assert_eq!(layers::chars(&s.st, color).colors, Color::ALL);
    done(&mut s);
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    done(&mut s);
    assert_eq!(s.who(), A);
    done(&mut s);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Priority));
    assert_eq!(s.st.turn.turn_number, 1);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Hand, DAWN).is_some());
    assert!(s.find(B, Hand, MINE).is_some());
}

#[test]
fn cr_603_3_pregame_entries_wait_for_first_priority() {
    let trigger=START.replace("S:Mode$ Continuous | Affected$ Permanent.nonLand+YouCtrl | SetColor$ All | Description$ Text.",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ 3");
    let cat = forge_test_catalog(&[&trigger], &[]);
    let cfg = GameConfig {
        starting_hand_size: 1,
        ..GameConfig::constructed_1v1()
    };
    let decks = [
        vec![cat.find(DAWN).unwrap()],
        vec![cat.find("Forest").unwrap()],
    ];
    let mut s = Script::new(new_game(cfg, cat, &decks, 325).unwrap());
    s.pick("first", |_, o| *o == OptionDesc::Player { player: A });
    keep(&mut s);
    choose(&mut s, DAWN);
    done(&mut s);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OpeningHand));
    assert!(s.st.stack.is_empty());
    done(&mut s);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Priority));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn cr_103_5_no_early_action_and_no_bottomed_card() {
    let mut s = setup(&[&[DAWN, COLOR], &["Forest"; 2]], A);
    s.pick("redraw", |_, o| *o == OptionDesc::Mulligan);
    s.pick("keep", |_, o| *o == OptionDesc::Keep);
    assert_eq!(s.kind(), ChoiceKind::MulliganBottom);
    choose(&mut s, DAWN);
    keep(&mut s);
    assert!(s.find(A, Library, DAWN).is_some());
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|s, o| matches!(o, OptionDesc::Card{card} if s.name(*card)==COLOR)));
}

#[test]
fn cr_400_2_waiting_and_events_cannot_distinguish_a_declined_action_from_a_miss() {
    let mut public = vec![];
    for other in ["Forest", DAWN] {
        let mut s = setup(&[&[other], &["Island"]], A);
        keep(&mut s);
        let hidden = s.find(A, Hand, other).unwrap();
        let own = player_view(&s.st, A);
        assert_eq!(own.decision.as_ref(), Some(s.decision()));
        let prompt = harness::text::decision_prompt(&own, s.decision());
        assert!(prompt.contains("battlefield"));
        assert_eq!(prompt.contains(DAWN), other == DAWN);
        for seat in [Seat::Spectator, Seat::Player(B)] {
            let v = seat_view(&s.st, seat);
            assert_eq!(v.waiting, Some((A, ChoiceKind::OpeningHand)));
            assert!(v.decision.is_none() && v.revealed.is_empty());
        }
        let mut view = EventView::new(&s.st, Seat::Player(B));
        let n = s.events.len();
        let before = stable_hash(&s.st);
        let invalid = s.options().len();
        assert!(step(&mut s.st, Response::Pick(vec![invalid])).is_err());
        assert_eq!(stable_hash(&s.st), before);
        done(&mut s);
        let events = view.redact(&s.events[n..]);
        assert!(events.iter().all(|e| !object_ids(e).contains(&hidden)));
        public.push((player_view(&s.st, B), events));
    }
    assert_eq!(public[0], public[1]);
}

#[test]
fn cr_103_6a_enter_with_counter_then_exile_replay_and_resume_the_same_hand() {
    let mut s = setup(&[&[MINE, DAWN, "Forest"], &[MINE, COLOR, "Island"]], A);
    keep(&mut s);
    done(&mut s);
    let old = s.find(B, Hand, MINE).unwrap();
    let mut public = EventView::new(&s.st, Seat::Player(A));
    let n = s.events.len();
    choose(&mut s, MINE);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OpeningExile));
    let land = s.find(B, Battlefield, MINE).unwrap();
    assert_ne!(land, old);
    assert_eq!(s.st.object(land).counters_of(CounterKind::CHARGE), 1);
    assert_eq!(s.st.player(B).lands_played_this_turn, 0);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Decline));
    assert!(player_view(&s.st, A).decision.is_none());
    let mut replay = load_json(&save_json(&s.st)).unwrap();
    let mut live = s.st.clone();
    let i = s
        .options()
        .iter()
        .position(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)==COLOR))
        .unwrap();
    for state in [&mut replay, &mut live] {
        let out = step(state, Response::Pick(vec![i])).unwrap();
        assert_eq!(out.next.unwrap().options, [OptionDesc::Decline]);
    }
    choose(&mut s, COLOR);
    assert_eq!(stable_hash(&replay), stable_hash(&s.st));
    assert_eq!(stable_hash(&live), stable_hash(&s.st));
    assert_eq!(s.who(), B);
    assert!(s.find(B, Exile, COLOR).is_some());
    let private = s.find(B, Hand, "Island").unwrap();
    let log = public.redact(&s.events[n..]);
    assert!(log.iter().all(|e| !object_ids(e).contains(&private)));
    assert!(log.iter().any(|e| object_ids(e).contains(&land)));
    done(&mut s);
    s.pass();
    let types = yields(&s, land);
    assert_eq!(types.len(), 5);
    assert!(!types.contains(&Colorless));
    s.tap(MINE, Red);
    assert_eq!(s.st.player(B).mana_pool.amounts[Red.index()], 1);
}

#[test]
fn cr_101_3_no_remaining_card_does_not_prevent_the_action() {
    let mut s = setup(&[&[MINE], &[MINE]], A);
    keep(&mut s);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    done(&mut s);
    choose(&mut s, MINE);
    done(&mut s);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Battlefield, MINE).is_some());
    assert!(s.st.zones.exile.is_empty());
    s.pass_all();
    if s.st.turn.step == engine_core::turn::Step::Draw {
        s.pass_all();
    }
    s.pick("play normally", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    let normal = s.find(A, Battlefield, MINE).unwrap();
    assert_eq!(s.st.object(normal).counters_of(CounterKind::CHARGE), 0);
    assert_eq!(yields(&s, normal), [Colorless]);
}

#[test]
fn cr_106_7_reflected_yield_and_payment_follow_the_counter() {
    const MIRROR: &str = "Name:Test Mine Mirror\nManaCost:no cost\nTypes:Land\n\
        A:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.OppCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
    const SPELL: &str = "Name:Test Red Spark\nManaCost:R\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    for n in [0, 2] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[LAND, MIRROR, SPELL], &[]),
            325,
        );
        let mine = sc.card(B, Battlefield, MINE);
        if n > 0 {
            sc.counters(mine, CounterKind::CHARGE, n);
        }
        sc.tapped(mine);
        let mirror = sc.card(A, Battlefield, "Test Mine Mirror");
        sc.card(A, Hand, "Test Red Spark");
        let mut s = Script::new(sc.build());
        assert_eq!(yields(&s, mirror).contains(&Colorless), n == 0);
        assert_eq!(s.can_cast("Test Red Spark"), n > 0);
        if n > 0 {
            s.cast("Test Red Spark").pay().pass_all();
            assert_eq!(s.st.player(A).life, 22);
        }
    }
}

#[test]
fn cr_400_3_only_opponents_cards_going_to_their_graveyards_are_exiled() {
    const SEAL: &str = "Name:Test Gate Seal\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
        SVar:Banish:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
    const MILL: &str = "Name:Test Mill Pair\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Mill | Defined$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SEAL, MILL], &[]),
        325,
    );
    sc.card(A, Battlefield, "Test Gate Seal");
    sc.card(A, Hand, "Test Mill Pair");
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Mill Pair").pay().pass_all();
    assert!(s.find(A, Graveyard, "Forest").is_some());
    assert!(s.find(B, Exile, "Forest").is_some());
    assert!(s.find(A, Graveyard, "Test Mill Pair").is_some());
}

#[test]
fn unsupported_openings_and_noncomplementary_mana_pairs_stay_blocked() {
    for bad in [
        START.replace("Hand:Start", "Hand:Start:Unknown"),
        START.replace("DB$ ChangeZone", "DB$ Reveal"),
        START.replace("Origin$ Hand", "Origin$ Library"),
        START.replace("Defined$ Self", "Defined$ You"),
        START.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
        LAND.replace("Mandatory$ True", "Mandatory$ False"),
        LAND.replace("CounterNum$ 1", "CounterNum$ 2"),
        LAND.replace("ConditionSVarCompare$ GE1", "ConditionSVarCompare$ GE2"),
        LAND.replace("Count$CardCounters", "Count$Valid"),
        LAND.replace("Cost$ T", "Cost$ 1 T"),
        LAND.replace("Produced$ Any", "Produced$ Any | Amount$ 2"),
        LAND.replace("Destination$ Exile", "Destination$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
