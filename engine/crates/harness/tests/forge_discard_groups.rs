//! D-349. See docs/rules-notes/d349-discard-groups.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WIND: &str = "Name:Test Gust\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 3 | SpellDescription$ Text.\nOracle:Each player discards three cards at random.";
const PAIR: &str = "Name:Test Double Gust\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ You | Mode$ Random | NumCards$ 1 | SubAbility$ Again | SpellDescription$ Text.\nSVar:Again:DB$ Discard | Defined$ You | Mode$ Random | NumCards$ 1\nOracle:Discard a card at random. Discard a card at random.";
const STONE: &str = "Name:Test Pebble\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const WATCH: &str = "Name:Test Gale Keeper\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ DiscardedAll | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | Defined$ TriggeredPlayer | LifeAmount$ N\nSVar:N:TriggerCount$Amount\nOracle:Text.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, WIND, PAIR, STONE], &[]),
        349,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Gale Keeper");
    sc
}

#[test]
fn each_player_has_one_group_and_their_own_count() {
    let mut sc = setup(WATCH);
    sc.cards(A, Hand, &["Test Gust", "Forest"]);
    sc.cards(B, Hand, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Gust").pay().pass_all().keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![0, 1]));
    assert!(s.st.stack.iter().all(|o| o.subject.is_none()));
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        for (p, life) in [(A, 41), (B, 43), (C, 40)] {
            assert_eq!(g.st.player(p).life, life);
        }
    }
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn only_qualifying_cards_count_and_no_matches_never_triggers() {
    let watch = WATCH.replace(
        "ValidPlayer$ Player",
        "ValidPlayer$ You | ValidCard$ Card.Artifact",
    );
    for (cards, gain) in [
        (["Forest", "Test Pebble", "Test Pebble"], 2),
        (["Forest"; 3], 0),
    ] {
        let mut sc = setup(&watch);
        sc.card(A, Hand, "Test Gust");
        sc.cards(A, Hand, &cards);
        sc.card(B, Hand, "Test Pebble");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, "Test Gale Keeper").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("you discard one or more artifact cards"),
            "{text}"
        );
        s.cast("Test Gust").pay().pass_all().keep_graveyard_order();
        assert_eq!(s.st.stack.len(), usize::from(gain > 0));
        if gain > 0 {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 40 + gain);
    }
}

#[test]
fn separate_instructions_in_one_resolution_are_separate_groups() {
    for limited in [false, true] {
        let filter = if limited {
            "ValidPlayer$ You | ActivationLimit$ 1"
        } else {
            "ValidPlayer$ You"
        };
        let watch = WATCH.replace("ValidPlayer$ Player", filter);
        let mut sc = setup(&watch);
        sc.cards(A, Hand, &["Test Double Gust", "Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Double Gust").pay().pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Discarded { player: A, .. })),
            2
        );
        if !limited {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1])).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if limited { 41 } else { 42 });
    }
}

#[test]
fn no_unbound_card_first_occurrence_or_unsupported_group() {
    for (before, after) in [
        ("DiscardedAll", "Discarded"),
        ("TriggeredPlayer", "TriggeredCardOwner"),
        ("ValidPlayer$ Player", "ValidPlayer$ You | Random$ True"),
        (
            "ValidPlayer$ Player",
            "ValidPlayer$ Player | FirstTime$ True",
        ),
        (
            "ValidPlayer$ Player",
            "ValidPlayer$ You | ValidCard$ Creature | FirstTime$ True",
        ),
        (
            "ValidPlayer$ Player",
            "ValidPlayer$ You | ValidCard$ Card.Artifact+Creature",
        ),
        (
            "Oracle:Text.",
            "Oracle:Whenever one or more players discard one or more cards, text.",
        ),
    ] {
        let watch = WATCH.replace(before, after);
        assert!(!forge_test_blockers(&watch).is_empty(), "{after}");
    }
}

// D-1486. See docs/rules-notes/d1486-first-discard-batch.md.
fn first_watch(nonland: bool) -> String {
    let filter = if nonland {
        "ValidPlayer$ You | ValidCard$ Card.nonLand | FirstTime$ True"
    } else {
        "ValidPlayer$ You | FirstTime$ True"
    };
    WATCH.replace("ValidPlayer$ Player", filter)
}

#[test]
fn the_first_group_counts_every_match_and_does_not_follow_the_card_to_a_later_group() {
    for nonland in [true, false] {
        let mut sc = setup(&first_watch(nonland));
        sc.cards(
            A,
            Hand,
            &["Test Gust", "Test Pebble", "Forest", "Test Pebble"],
        );
        sc.card(B, Hand, "Test Pebble");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, "Test Gale Keeper").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("for the first time each turn"), "{text}");
        s.cast("Test Gust").pay().pass_all().keep_graveyard_order();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(A).nonlands_discarded_this_turn, 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, if nonland { 42 } else { 43 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    let mut sc = setup(&first_watch(false));
    sc.cards(A, Hand, &["Test Double Gust", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Double Gust").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn prior_paid_discards_count_even_before_the_watcher_enters_and_land_is_not_a_nonland() {
    use engine_core::OptionDesc;
    let tax = "Name:Test Paper Toll\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for (nonland, first, expect) in [
        (true, "Forest", true),
        (true, "Test Pebble", false),
        (false, "Forest", false),
    ] {
        let watch = first_watch(nonland).replace("ManaCost:1", "ManaCost:0");
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&watch, WIND, STONE, tax], &[]),
            1486,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let cost = sc.card(A, Hand, first);
        sc.cards(
            A,
            Hand,
            &[
                "Test Paper Toll",
                "Test Gale Keeper",
                "Test Gust",
                "Test Pebble",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Paper Toll")
            .pick(
                "cost",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==cost),
            )
            .pay()
            .pass_all();
        assert_eq!(s.st.player(A).discarded_this_turn, 1);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.cast("Test Gale Keeper")
            .pay()
            .pass_all()
            .cast("Test Gust")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(expect));
    }
}
