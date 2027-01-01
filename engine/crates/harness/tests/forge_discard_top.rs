//! D-1223. See docs/rules-notes/d1223-discard-top.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    seat_view, step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOX: &str = "Name:Test Memory Box\nManaCost:2\nTypes:Artifact\n\
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Store | Optional$ True | Description$ Text.\n\
SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Cycling:0\nOracle:Text.";
const WIND: &str = "Name:Test Wild Wind\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 3 | SpellDescription$ Text.\nOracle:Each player discards three cards at random.";
const WATCH: &str = "Name:Test Sundial\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Discarded | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
T:Mode$ Discarded | ValidCard$ Creature.YouOwn | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut defs = vec![BOX, FOX, WIND, WATCH];
    defs.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&defs, &[]),
        1223,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Memory Box");
    sc
}

fn accept(s: &mut Script, old: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    assert_eq!(s.who(), A);
    s.pick(
        "park card",
        |_, o| matches!(o, OptionDesc::Card { card } if *card == old),
    );
}

#[test]
fn owner_sees_the_random_card_others_see_the_discard_without_its_characteristics() {
    let mut sc = setup(&[]);
    sc.card(A, Battlefield, "Test Sundial");
    sc.card(A, Hand, "Test Wild Wind");
    let fox = sc.card(A, Hand, "Test Snow Fox");
    sc.card(B, Hand, "Test Snow Fox");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let id = s.find(A, Battlefield, "Test Memory Box").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("an effect causes you to discard") && text.contains("top of your library"),
        "{text}"
    );
    s.cast("Test Wild Wind").pay().pass_all();
    assert!(seat_view(&s.st, Seat::Player(B)).decision.is_none());
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![9])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    accept(&mut s, fox);
    let new = s.find(A, Library, "Test Snow Fox").unwrap();
    assert_eq!(s.st.zones.libraries[A.index()].last(), Some(&new));
    assert!(s.find(B, Graveyard, "Test Snow Fox").is_some());
    for seat in [Seat::Player(B), Seat::Spectator] {
        let seen = EventView::new(&start, seat).redact(&s.events);
        assert!(seen.iter().any(|e| matches!(
            e,
            Event::Discarded {
                player: A,
                card: HIDDEN
            }
        )));
        assert!(
            !seen.iter().any(
                |e| matches!(e, Event::Identified { object, .. } if [fox,new].contains(object))
            )
        );
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, None);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn simultaneous_discards_are_ordered_privately_after_individual_choices() {
    let mut sc = setup(&[]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Wild Wind",
            "Test Snow Fox",
            "Test Memory Box",
            "Forest",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Wild Wind").pay().pass_all();
    for _ in 0..3 {
        assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
        let OptionDesc::Card { card } = s.options()[0] else {
            unreachable!()
        };
        if s.name(card) == "Forest" {
            s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
        } else {
            accept(&mut s, card);
        }
    }
    assert_eq!(s.kind(), ChoiceKind::ScryOrder);
    assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut other = Script::new(saved.st.clone());
    for (g, order) in [
        (&mut s, vec![0, 1]),
        (&mut saved, vec![0, 1]),
        (&mut other, vec![1, 0]),
    ] {
        let first = order[0];
        let OptionDesc::Card { card } = g.options()[first] else {
            unreachable!()
        };
        let name = g.name(card);
        g.respond(Response::Order(order));
        assert_eq!(
            g.name(*g.st.zones.libraries[A.index()].last().unwrap()),
            name
        );
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert!(g.find(A, Graveyard, "Test Wild Wind").is_some());
    }
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_ne!(s.st.state_hash(), other.st.state_hash());
    assert_eq!(saved.events, other.events);
}

#[test]
fn cycling_and_discard_costs_are_ineligible() {
    let fee = "Name:Test Gate Toll\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for cycle in [false, true] {
        let mut sc = setup(&[fee]);
        let hand = sc.card(A, Hand, "Test Snow Fox");
        if !cycle {
            sc.card(A, Hand, "Test Gate Toll");
        }
        let mut s = Script::new(sc.build());
        if cycle {
            s.activate("Test Snow Fox").pay();
        } else {
            s.cast("Test Gate Toll")
                .pick(
                    "discard",
                    |_, o| matches!(o,OptionDesc::Card{card} if *card==hand),
                )
                .pay();
        }
        assert!(s.find(A, Graveyard, "Test Snow Fox").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
    }
}

#[test]
fn connive_gets_no_counter_for_a_hidden_nonland() {
    let plan = "Name:Test Skulk\nManaCost:0\nTypes:Sorcery\nA:SP$ Connive | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for hide in [false, true] {
        let mut sc = setup(&[plan]);
        let spy = sc.card(A, Battlefield, "Test Snow Fox");
        sc.card(A, Hand, "Test Skulk");
        let hand = sc.card(A, Hand, "Test Memory Box");
        let mut s = Script::new(sc.build());
        s.cast("Test Skulk")
            .target_object(spy)
            .pay()
            .pass_all()
            .pick(
                "discard",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==hand),
            );
        if hide {
            accept(&mut s, hand);
        } else {
            s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
        }
        assert_eq!(
            s.st.object(spy).counters_of(CounterKind::PlusOne),
            u32::from(!hide)
        );
        assert_eq!(s.count(|e| matches!(e, Event::Connived { .. })), 1);
    }
}

#[test]
fn madness_and_a_commander_recheck_the_new_destination() {
    let cat =
        "Name:Test Mad Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nK:Madness:0\nOracle:Text.";
    for use_box in [false, true] {
        let mut sc = setup(&[cat]);
        sc.card(A, Hand, "Test Wild Wind");
        let hand = sc.card(A, Hand, "Test Mad Cat");
        let mut s = Script::new(sc.build());
        s.cast("Test Wild Wind").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.pick(
            "first replacement",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if (*source!=hand)==use_box),
        );
        if use_box {
            accept(&mut s, hand);
        }
        assert_eq!(s.st.stack.len(), usize::from(!use_box));
        assert!(
            s.find(A, if use_box { Library } else { Exile }, "Test Mad Cat")
                .is_some()
        );
    }
    let mut sc = setup(&[]);
    sc.card(A, Hand, "Test Wild Wind");
    let hand = sc.commander(A, Hand, "Test Snow Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Wild Wind").pay().pass_all();
    accept(&mut s, hand);
    s.pick("command", |_, o| matches!(o, OptionDesc::Accept));
    assert!(s.find(A, Command, "Test Snow Fox").is_some());
}

#[test]
fn unrelated_causes_destinations_and_side_effects_stay_blocked() {
    for (key, other) in [
        ("EffectOnly$ True", "EffectOnly$ False"),
        ("Discard$ True", "Discard$ False"),
        ("Card.YouCtrl", "Card.OppCtrl"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        ("NoShuffle$ True", "NoShuffle$ False"),
        ("Optional$ True", "Optional$ False"),
        ("Hidden$ True", "Hidden$ False"),
        ("ReplacedCard", "ReplacedCard | LibraryPosition$ -1"),
        ("ReplacedCard", "ReplacedCard | SubAbility$ Extra"),
    ] {
        let bad = BOX.replace(key, other);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cleanup_and_unless_payments_are_not_effect_discards() {
    let mut sc = setup(&[]);
    sc.turn(A, Step::End);
    sc.cards(A, Hand, &["Test Snow Fox"; 8]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Graveyard, "Test Snow Fox").is_some());

    let offer = "Name:Test Bad Bargain\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ You | NumCards$ 2 | UnlessType$ Artifact | Mode$ TgtChoose | SpellDescription$ Text.\nOracle:Discard two cards unless you discard an artifact card.";
    for pay in [false, true] {
        let mut sc = setup(&[offer]);
        sc.cards(
            A,
            Hand,
            &["Test Bad Bargain", "Test Memory Box", "Test Snow Fox"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Bad Bargain").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::DiscardInstead { n: 2 });
        if pay {
            s.pick("pay", |_, o| matches!(o, OptionDesc::Card { .. }));
            assert!(s.find(A, Graveyard, "Test Memory Box").is_some());
            assert!(s.find(A, Hand, "Test Snow Fox").is_some());
        } else {
            s.pick("discard both", |_, o| matches!(o, OptionDesc::Decline));
            if s.kind() == ChoiceKind::Discard {
                s.respond(Response::Pick(vec![0, 1]));
            }
            for _ in 0..2 {
                assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
                s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            }
            assert!(s.find(A, Graveyard, "Test Memory Box").is_some());
            assert!(s.find(A, Graveyard, "Test Snow Fox").is_some());
        }
    }
}

#[test]
fn a_hidden_discard_still_counts_toward_the_number_discarded() {
    let renew = "Name:Test Fresh Study\nManaCost:0\nTypes:Instant\n\
A:SP$ Discard | Mode$ Hand | Defined$ You | RememberDiscarded$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
SVar:Draw:DB$ Draw | NumCards$ N | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
SVar:N:Remembered$Amount\nOracle:Text.";
    let mut sc = setup(&[renew]);
    sc.card(A, Hand, "Test Fresh Study");
    let fox = sc.card(A, Hand, "Test Snow Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Fresh Study").pay().pass_all();
    accept(&mut s, fox);
    let drawn = s.find(A, Hand, "Test Snow Fox").unwrap();
    assert_ne!(drawn, fox);
    assert!(s.st.object(drawn).arrived.drawn);
    assert!(!s.st.object(drawn).arrived.discarded);
}
#[test]
fn a_reveal_defines_the_discarded_cards_type_but_a_private_look_does_not() {
    let typed = "Name:Test Fox Watch\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Discarded | ValidCard$ Creature.YouOwn | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    for reveal in [false, true] {
        let mode = if reveal {
            "RevealYouChoose"
        } else {
            "LookYouChoose"
        };
        let text = if reveal {
            "Target player reveals their hand."
        } else {
            "Look at target player's hand."
        };
        let spell = format!(
            "Name:Test Inspect\nManaCost:0\nTypes:Instant\nA:SP$ Discard | ValidTgts$ Player | Mode$ {mode} | DiscardValid$ Card.nonLand | NumCards$ 1 | SpellDescription$ Text.\nOracle:{text}"
        );
        let mut sc = setup(&[typed, &spell]);
        sc.turn(B, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Fox Watch");
        let fox = sc.card(A, Hand, "Test Snow Fox");
        sc.card(A, Hand, "Test Memory Box");
        sc.card(B, Hand, "Test Inspect");
        let mut s = Script::new(sc.build());
        s.cast("Test Inspect")
            .target_player(A)
            .pay()
            .pass_all()
            .pick(
                "fox",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==fox),
            );
        accept(&mut s, fox);
        assert_eq!(s.st.stack.len(), usize::from(reveal));
        if reveal {
            assert_eq!(s.st.stack[0].subject, None);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 41);
        }
    }
}

#[test]
fn discard_before_if_you_do_is_a_resolution_cost() {
    let trigger = "Name:Test Exchange\nManaCost:0\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Toss | TriggerDescription$ You may discard any number of cards. If you do, gain that much life.\n\
SVar:Toss:DB$ Discard | AnyNumber$ True | Optional$ True | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | LifeAmount$ N | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Remembered$Amount\nOracle:You may discard any number of cards. If you do, gain that much life.";
    let mut sc = setup(&[trigger]);
    sc.turn(B, Step::End);
    sc.card(A, Battlefield, "Test Exchange");
    sc.card(A, Hand, "Test Snow Fox");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .pick("pay", |_, o| matches!(o, OptionDesc::Accept));
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Graveyard, "Test Snow Fox").is_some());
    assert_eq!(s.st.player(A).life, 41);
}
