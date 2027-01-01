//! D-752. See docs/rules-notes/d752-source-union.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WARDEN: &str = "Name:Test Mist Guard\nManaCost:1\nTypes:Creature Bear\nPT:2/2\n\
 S:Mode$ Continuous | Affected$ Card.Self,Knight.Other+YouCtrl | AddKeyword$ Flying | Condition$ PlayerTurn | Description$ Text.\nOracle:During your turn, this creature and other Knights you control have flying.";
const SONG: &str = "Name:Test Mist Singer\nManaCost:1\nTypes:Creature Bear\nPT:2/2\n\
 T:Mode$ Drawn | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Number$ 1 | Execute$ More | TriggerDescription$ Text.\n\
 SVar:More:DB$ PumpAll | ValidCards$ Card.Self,Knight.YouCtrl | NumAtt$ +X | NumDef$ +X\n\
 SVar:X:Count$ValidHand Card.YouOwn\nOracle:Whenever you draw your first card each turn, this creature and Knights you control get +X/+X until end of turn, where X is the number of cards in your hand.";
const SCOUT: &str = "Name:Test Mist Scout\nManaCost:0\nTypes:Creature Knight\nPT:2/2\nOracle:";
const DOG: &str = "Name:Test Mist Dog\nManaCost:0\nTypes:Creature Dog\nPT:2/2\nOracle:";
const DRAW: &str = "Name:Test Mist Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const KILL: &str = "Name:Test Mist Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn setup(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[extra, SCOUT, DOG, DRAW, KILL], &[]),
        752,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn a_static_grant_tracks_current_control_turn_and_new_entrants() {
    let mut sc = setup(WARDEN);
    let guard = sc.card(A, Battlefield, "Test Mist Guard");
    let dog = sc.card(A, Battlefield, "Test Mist Dog");
    let other = sc.card(B, Battlefield, "Test Mist Scout");
    sc.card(A, Hand, "Test Mist Scout");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guard)).join(" ");
    assert!(text.contains("and other Knights you control"), "{text}");
    s.cast("Test Mist Scout").pay().pass_all();
    let knight = s.find(A, Battlefield, "Test Mist Scout").unwrap();
    for id in [guard, dog, other, knight] {
        assert_eq!(
            chars(&s.st, id).has(Keyword::Flying),
            id == guard || id == knight
        );
    }
    let mut sc = setup(WARDEN);
    sc.turn(B, Step::PrecombatMain);
    let both = sc.cards(A, Battlefield, &["Test Mist Guard", "Test Mist Scout"]);
    let st = sc.build();
    for id in both {
        assert!(!chars(&st, id).has(Keyword::Flying));
    }
}
#[test]
fn on_resolution_count_the_source_once_and_exclude_later_entrants() {
    for subtype in ["Bear", "Knight"] {
        let mut sc = setup(&SONG.replace("Creature Bear", &format!("Creature {subtype}")));
        let singer = sc.card(A, Battlefield, "Test Mist Singer");
        let scout = sc.card(A, Battlefield, "Test Mist Scout");
        let dog = sc.card(A, Battlefield, "Test Mist Dog");
        let other = sc.card(B, Battlefield, "Test Mist Scout");
        sc.cards(A, Hand, &["Test Mist Cloud", "Test Mist Scout"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Cloud").pay().pass_all();
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(chars(&g.st, singer).power, Some(4));
            assert_eq!(chars(&g.st, scout).power, Some(4));
            assert_eq!(chars(&g.st, dog).power, Some(2));
            assert_eq!(chars(&g.st, other).power, Some(2));
            g.cast("Test Mist Scout").pay().pass_all();
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| chars(&g.st, id).power == Some(4))
                    .count(),
                2
            );
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
    }
}
#[test]
fn reject_multiple_sources_and_unbound_references() {
    for text in [
        WARDEN.replace("Knight.Other+YouCtrl", "Card.Self"),
        SONG.replace("Knight.YouCtrl", "Knight.YouCtrl+IsRemembered"),
        SONG.replace("Card.Self", "Card.Self+Other"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
#[test]
fn losing_the_source_in_response_does_not_remove_the_other_branch() {
    let mut sc = setup(SONG);
    let singer = sc.card(A, Battlefield, "Test Mist Singer");
    let scout = sc.card(A, Battlefield, "Test Mist Scout");
    sc.cards(A, Hand, &["Test Mist Cloud", "Test Mist Burst"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Cloud").pay().pass_all();
    s.cast("Test Mist Burst")
        .target_object(singer)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Mist Singer").is_some());
    assert_eq!(chars(&s.st, scout).power, Some(3));
}

// D-635. One move includes the original source and a union of opponents'
// permanents. Reaching the threshold is checked only at resolution.
const JUDGE:&str="Name:Test Mist Judge
ManaCost:2
Types:Legendary Planeswalker Ajani
Loyalty:4
A:AB$ ChangeZoneAll | Cost$ SubCounter<0/LOYALTY> | ConditionCheckSVar$ Now | ConditionSVarCompare$ GEBound | Planeswalker$ True | Ultimate$ True | ChangeType$ Card.Self,Creature.OppCtrl,Artifact.OppCtrl | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.
SVar:Now:Count$YourLifeTotal
SVar:Bound:Count$YourStartingLife/Plus.5
Oracle:[0]: If you have at least 5 life more than your starting life total, exile this planeswalker and each artifact and creature your opponents control.";
const TOWER: &str =
    "Name:Test Mist Tower\nManaCost:1\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:";
const RETREAT: &str = "Name:Test Mist Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Return target permanent to its owner's hand.";

#[test]
fn conditional_exile_takes_the_source_and_each_opponents_permanents_once() {
    let c = PlayerId(2);
    for (life, return_source) in [(44, false), (45, false), (46, true)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[JUDGE, SCOUT, TOWER, RETREAT], &[]),
            635,
        );
        for p in [A, B, c] {
            sc.library(p, "Island", 5);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.life(A, life);
        let walker = sc.card(A, Battlefield, "Test Mist Judge");
        sc.counters(walker, card_model::CounterKind::LOYALTY, 4);
        sc.card(A, Hand, "Test Mist Retreat");
        sc.card(A, Battlefield, "Test Mist Tower");
        sc.card(B, Battlefield, "Test Mist Tower");
        sc.card(c, Battlefield, "Test Mist Scout");
        sc.card(c, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(walker)).join(" ");
        assert!(
            text.contains("and all") && !text.contains("exile all this"),
            "{text}"
        );
        s.activate("Test Mist Judge");
        if return_source {
            s.cast("Test Mist Retreat")
                .target_object(walker)
                .pay()
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let enough = life >= 45;
        assert!(s.find(A, Battlefield, "Test Mist Tower").is_some());
        assert!(s.find(c, Battlefield, "Island").is_some());
        assert_eq!(s.find(A, Hand, "Test Mist Judge").is_some(), return_source);
        assert_eq!(
            s.find(A, Exile, "Test Mist Judge").is_some(),
            enough && !return_source
        );
        assert_eq!(s.find(B, Exile, "Test Mist Tower").is_some(), enough);
        assert_eq!(s.find(c, Exile, "Test Mist Scout").is_some(), enough);
        assert_eq!(
            s.st.zones.exile.len(),
            if enough {
                3 - usize::from(return_source)
            } else {
                0
            }
        );
    }
}
#[test]
fn a_source_union_needs_a_battlefield_move_and_an_independent_filter() {
    for bad in [
        JUDGE.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        JUDGE.replace("Creature.OppCtrl,Artifact.OppCtrl", "Card.Self"),
        JUDGE.replace("Creature.OppCtrl,Artifact.OppCtrl", "Creature.IsRemembered"),
        JUDGE.replace("Card.Self,", "Card.Self+Other,"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
