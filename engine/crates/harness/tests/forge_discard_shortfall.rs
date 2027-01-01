//! D-917. CR 101.4, 402.3, 701.9. Invented scripts.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Dew Collector";
const SOURCE: &str = "Name:Test Dew Collector\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Toss | TriggerDescription$ Text.\n\
 SVar:Toss:DB$ Discard | Mode$ TgtChoose | Defined$ Opponent | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Collect\n\
 SVar:Collect:DB$ Draw | NumCards$ N | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:N:PlayerCountOpponents$Amount/Minus.Remembered$Amount\nOracle:When this creature enters, each opponent discards a card. For each opponent who can't, you draw a card.";
const LAND: &str = "Name:Test Dew Vale\nManaCost:no cost\nTypes:Land\n\
 A:AB$ GainLife | Cost$ 0 | CheckSVar$ N | LifeAmount$ 2 | SorcerySpeed$ True | SpellDescription$ Text.\n\
 SVar:N:PlayerCount$HasPropertyHasCardsInHand_Card_LE1\nOracle:You gain 2 life. Activate only if a player has one or fewer cards in hand and only as a sorcery.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[source, LAND], &[]),
        917,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn discard_choices_are_private_and_only_the_opponent_with_no_card_counts() {
    let mut sc = scene(SOURCE);
    sc.cards(B, Hand, &["Forest", "Island"]);
    sc.cards(C, Hand, &["Forest", "Island"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("a card for each opponent who couldn't discard"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    s.respond(Response::Pick(vec![1]));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, C));
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.st.zones.hands[B.index()].len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        assert_eq!(g.st.zones.graveyards[B.index()].len(), 1);
        assert_eq!(g.st.zones.graveyards[C.index()].len(), 1);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn discarding_a_last_card_counts_as_a_discard_not_an_empty_hand() {
    for missing in 0..=3 {
        let mut sc = scene(SOURCE);
        for p in [B, C, D].into_iter().skip(missing) {
            sc.card(p, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        while s.kind() == ChoiceKind::Discard {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Discarded { .. })),
            3 - missing
        );
        assert_eq!(s.st.zones.hands[A.index()].len(), missing);
    }
}
#[test]
fn multipliers_scale_life_and_counter_rewards_independently() {
    for counters in [false, true] {
        let action = if counters {
            "PutCounter | CounterType$ P1P1 | CounterNum$ X"
        } else {
            "GainLife | LifeAmount$ X"
        };
        let script = SOURCE
            .replace("Draw | NumCards$ N", action)
            .replace("SVar:N:", "SVar:X:SVar$N/Times.2\nSVar:N:")
            .replace("you draw a card", "you get a reward");
        let mut sc = scene(&script);
        sc.card(C, Hand, "Island");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        if s.kind() == ChoiceKind::Discard {
            s.respond(Response::Pick(vec![0]));
        }
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if counters { 4 } else { 0 }
        );
        assert_eq!(s.st.player(A).life, if counters { 40 } else { 44 });
    }
}
#[test]
fn a_small_hand_can_belong_to_any_player_including_the_controller() {
    for low in [None, Some(A), Some(C), Some(D)] {
        let mut sc = scene(SOURCE);
        let land = sc.card(A, Battlefield, "Test Dew Vale");
        for p in [A, B, C, D] {
            if p != A {
                sc.card(p, Hand, "Forest");
            }
            if low != Some(p) {
                sc.card(p, Hand, "Forest");
            }
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(land)).join(" ");
        assert!(
            text.contains("a player has one or fewer cards in hand"),
            "{text}"
        );
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==land)),
            low.is_some()
        );
        if low.is_some() {
            s.activate("Test Dew Vale").pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn a_shortfall_requires_one_mandatory_discard_from_each_opponent() {
    for bad in [
        SOURCE.replace("NumCards$ 1", "NumCards$ 2"),
        SOURCE.replace("Defined$ Opponent", "Defined$ Player"),
        SOURCE.replace("Defined$ Opponent", "Defined$ You"),
        SOURCE.replace("RememberDiscarded$ True | ", ""),
        SOURCE.replace("Minus.Remembered$Amount", "Minus.1Bogus"),
        LAND.replace("Card_LE1", "Card_LEQ"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_discard_replaced_by_an_exile_still_counts() {
    let rule = "Name:Test Sunlight\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
 Oracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, rule], &[]),
        917,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Sunlight");
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    if s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(B, Exile, "Island").is_some());
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn a_small_hand_intervening_condition_checks_again_at_resolution() {
    let rule = "Name:Test Dew Wheel\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ N | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\n\
 SVar:N:PlayerCount$HasPropertyHasCardsInHand_Card_LE1\nOracle:At the beginning of your upkeep, if a player has one or fewer cards in hand, you gain 3 life.";
    let draw = "Name:Test Dew Wind\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[draw, rule], &[]),
        917,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Dew Wheel");
    sc.cards(A, Hand, &["Test Dew Wind", "Island", "Island"]);
    sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Dew Wind")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
