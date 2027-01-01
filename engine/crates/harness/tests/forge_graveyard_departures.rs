//! D-2494. CR 108.2, 400.7, 601.2a, 602.5, 603.4, 608.2a,h.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SUN: &str = "Test Elm Sun";
const FOX: &str = "Test Elm Fox";
const BOX: &str = "Test Elm Lamp";
const GAIN: &str = "Test Elm Gift";
const FIELD: &str = "graveyard_departures_this_turn";
const SIGNAL: &str = "Name:Test Elm Sun\nManaCost:0\nTypes:Creature Human\nPT:3/3\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Burn | CheckSVar$ Eligible | TriggerDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | Defined$ Opponent | NumDmg$ Damage\n\
SVar:Eligible:Count$LeftGraveyardThisTurn Card.YouOwn\nSVar:Damage:Count$CardPower\nOracle:Text.";
const MAKER: &str = "Name:Test Elm Lamp\nManaCost:0\nTypes:Artifact\n\
A:AB$ Token | Cost$ T | TokenScript$ test_elm_bat | TokenOwner$ You | PlayerTurn$ True | CheckSVar$ Ready | SpellDescription$ Text.\n\
SVar:Ready:Count$LeftGraveyardThisTurn Card.YouOwn\nOracle:Text.";
const BAT: &str =
    "Name:Test Elm Bat\nManaCost:no cost\nColors:black\nTypes:Creature Bat\nPT:1/1\nOracle:";
const READER: &str = "Name:Test Elm Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\n\
A:AB$ Draw | Cost$ T PayLife<1> | CheckSVar$ Ready | SVarCompare$ GE3 | SpellDescription$ Text.\n\
SVar:Ready:Count$LeftGraveyardThisTurn Card.YouOwn/Plus.Alternate\nSVar:Alternate:PlayerCountPropertyYou$SacrificedThisTurn Food/Times.3\nOracle:Text.";
const FOOD: &str = "Name:Test Elm Fruit\nManaCost:0\nTypes:Artifact Food\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Elm Gift\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Elm Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Elm Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[SIGNAL, MAKER, READER, FOOD, GIFT, BACK, FALL],
            &[("test_elm_bat", BAT)],
        ),
        2494,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn can(s: &Script, name: &str) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==name))
}
#[test]
fn a_flashback_before_the_watcher_enters_counts_and_the_departed_source_deals_damage() {
    let mut sc = scene(A);
    sc.cards(A, Hand, &[SUN, "Test Elm Fall"]);
    sc.card(A, Graveyard, GAIN);
    let mut s = Script::new(sc.build());
    assert!(!save_json(&s.st).contains(FIELD));
    s.cast_with(GAIN).pay().pass_all();
    assert!(save_json(&s.st).contains(FIELD));
    s.cast(SUN).pass_all();
    let id = s.find(A, Battlefield, SUN).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("if a card left your graveyard this turn"),
        "{text}"
    );
    s.pass_all();
    assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::End, 1));
    s.cast("Test Elm Fall")
        .target_object(id)
        .pass_all()
        .pass_all();
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 17);
    }
    s.pass_all();
    assert_ne!(s.st.turn.active, A);
    assert!(!save_json(&s.st).contains(FIELD));
}
#[test]
fn a_first_departure_after_the_end_step_begins_is_too_late() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, SUN);
    sc.card(A, Graveyard, GAIN);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::End, 0));
    s.cast_with(GAIN).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 20);
}
#[test]
fn count_each_departure_even_for_the_same_physical_card_or_accept_one_food() {
    for food in [false, true] {
        let mut sc = scene(A);
        let reader = sc.card(A, Battlefield, FOX);
        sc.card(A, Battlefield, "Test Elm Fruit");
        sc.card(A, Graveyard, GAIN);
        sc.cards(A, Hand, &["Test Elm Return"; 2]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(reader)).join(" ");
        assert!(
            text.contains("three or more") && text.contains("sacrificed a Food"),
            "{text}"
        );
        assert!(!can(&s, FOX));
        if food {
            s.activate("Test Elm Fruit").pass_all();
            assert!(!save_json(&s.st).contains(FIELD));
        } else {
            for _ in 0..2 {
                let gift = s.find(A, Graveyard, GAIN).unwrap();
                s.cast("Test Elm Return").target_object(gift).pass_all();
                s.cast(GAIN).pass_all();
                assert!(!can(&s, FOX));
            }
            s.cast_with(GAIN).pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert!(can(g, FOX));
            let life = g.st.player(A).life;
            g.activate(FOX).pay().pass_all();
            assert_eq!(g.st.player(A).life, life - 1);
            assert_eq!(g.st.player(A).drawn_this_turn, 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn owner_and_turn_are_independent_restrictions() {
    for active in [A, C] {
        let mut sc = scene(active);
        sc.card(A, Battlefield, BOX);
        let mine = sc.card(A, Graveyard, GAIN);
        let theirs = sc.card(B, Graveyard, GAIN);
        sc.cards(A, Hand, &["Test Elm Return"; 2]);
        let mut s = Script::new(sc.build());
        for id in [theirs, mine] {
            if s.who() != A {
                s.pass();
            }
            s.cast("Test Elm Return").target_object(id).pass_all();
            if active == C {
                s.pass();
            }
            assert_eq!(s.who(), A);
            assert_eq!(can(&s, BOX), active == A && id == mine);
        }
        if active == A {
            s.activate(BOX).pass_all();
            assert!(s.find(A, Battlefield, "Test Elm Bat").is_some());
        }
    }
}
#[test]
fn an_unused_definition_in_the_catalog_adds_no_replay_history() {
    let mut sc = scene(A);
    sc.card(A, Graveyard, GAIN);
    let mut s = Script::new(sc.build());
    s.cast_with(GAIN).pay().pass_all();
    assert!(!save_json(&s.st).contains(FIELD));
}
#[test]
fn unsupported_owners_filters_and_unrelated_sacrifice_amounts_stay_blocked() {
    assert!(forge_test_blockers(READER).is_empty());
    for bad in [
        READER.replace("Card.YouOwn", "Card.OppOwn"),
        READER.replace("Card.YouOwn", "Card.Creature+YouOwn"),
        READER.replace("Food/Times.3", "Food/Times.2"),
        READER.replace("GE3", "GE4"),
        READER.replace("Plus.Alternate", "Minus.Alternate"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
