//! D-2469. CR 113.6m, 121.2, 122.1h, 122.6, 400.7, 603.2c, 603.5.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Test Archive Fox";
const BAT: &str = "Test Archive Bat";
const BIRD: &str = "Test Archive Bird";
const BACK: &str = "Name:Test Archive Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\n\
T:Mode$ Drawn | Number$ 2 | ValidPlayer$ Player.Opponent | TriggerZones$ Graveyard | OptionalDecider$ You | Execute$ Back\n\
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand\nOracle:You may return this card from your graveyard to your hand.";
const PAID: &str = "Name:Test Archive Bat\nManaCost:0\nTypes:Creature Bat\nPT:1/2\n\
T:Mode$ Drawn | Number$ 2 | ValidCard$ Card.YouCtrl | TriggerZones$ Graveyard | Execute$ Back\n\
SVar:Back:AB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Cost$ U | WithCountersType$ FINALITY\nOracle:You may pay {U}. If you do, return this card from your graveyard to the battlefield with a finality counter on it.";
const ALWAYS: &str = "Name:Test Archive Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
T:Mode$ Drawn | Number$ 3 | ValidCard$ Card.YouCtrl | TriggerZones$ Graveyard | Execute$ Back\n\
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\nOracle:Return this card from your graveyard to the battlefield tapped.";
const SINGLE: &str = "Name:Test Archive Page\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 1\nOracle:Text.";
const SET: &str = "Name:Test Archive Stack\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 4\nOracle:Text.";
const KILL: &str = "Name:Test Archive Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const FREE: &str = "Name:Test Archive Dawn\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Battlefield\nOracle:Text.";
const LIMIT: &str = "Name:Test Archive Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BACK, PAID, ALWAYS, SINGLE, SET, KILL, FREE, LIMIT], &[]),
        2469,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Archive Page",
            "Test Archive Page",
            "Test Archive Stack",
            "Test Archive Stack",
            "Test Archive Fall",
            "Test Archive Dawn",
        ],
    );
    sc
}
fn draw(s: &mut Script, p: PlayerId, four: bool) {
    s.cast(if four {
        "Test Archive Stack"
    } else {
        "Test Archive Page"
    })
    .target_player(p)
    .pass_all();
}
fn answer(s: &mut Script, yes: bool) {
    assert_eq!(s.who(), A);
    s.pick("return", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn each_opponents_second_draw_is_independent_and_earlier_draws_count() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    draw(&mut s, B, false);
    draw(&mut s, C, false);
    assert!(s.st.stack.is_empty());
    s.cast("Test Archive Fall").target_object(fox).pass_all();
    draw(&mut s, B, true);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    answer(&mut s, false);
    let old = s.find(A, Graveyard, FOX).unwrap();
    let text = rules_text(s.st.card_def(old)).join(" ").to_lowercase();
    assert!(
        text.contains("an opponent draws their second card")
            && text.contains("you may")
            && text.contains("from your graveyard"),
        "{text}"
    );
    draw(&mut s, C, true);
    assert_eq!(s.st.stack.len(), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        answer(g, true);
        assert!(g.find(A, Hand, FOX).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&restored.st));
}
#[test]
fn no_trigger_for_own_draws_wrong_zone_or_prevented_opponent_draws() {
    for which in 0..3 {
        let mut sc = scene();
        sc.card(A, if which == 1 { Battlefield } else { Graveyard }, FOX);
        if which == 2 {
            sc.card(A, Battlefield, "Test Archive Lock");
        }
        let mut s = Script::new(sc.build());
        let p = if which == 0 { A } else { B };
        draw(&mut s, p, true);
        assert_eq!(
            s.st.player(p).drawn_this_turn,
            if which == 2 { 1 } else { 4 }
        );
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn third_draw_from_a_group_mandatorily_returns_the_card_tapped() {
    let mut sc = scene();
    sc.card(A, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    draw(&mut s, B, true);
    assert!(s.st.stack.is_empty());
    draw(&mut s, A, true);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.object(s.find(A, Battlefield, BIRD).unwrap()).tapped);
}
#[test]
fn the_trigger_cannot_find_another_graveyard_object() {
    let mut sc = scene();
    let old = sc.card(A, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    draw(&mut s, A, true);
    s.cast("Test Archive Dawn").target_object(old).pass_all();
    s.cast("Test Archive Fall").target(BIRD).pass_all();
    let new = s.find(A, Graveyard, BIRD).unwrap();
    assert_ne!(old, new);
    s.pass_all();
    assert!(s.st.still_there(new));
    assert!(s.find(A, Battlefield, BIRD).is_none());
}
#[test]
fn paid_entry_needs_real_mana_and_finality_replaces_a_later_death() {
    for (mana, pay) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene();
        sc.card(A, Graveyard, BAT);
        if mana {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        draw(&mut s, A, true);
        s.pass_all();
        if mana {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            answer(&mut s, pay);
        }
        assert_eq!(s.find(A, Graveyard, BAT).is_none(), pay);
        if pay {
            let id = s.find(A, Battlefield, BAT).unwrap();
            assert_eq!(s.st.object(id).counters_of(CounterKind::FINALITY), 1);
            s.cast("Test Archive Fall").target_object(id).pass_all();
            assert!(s.find(A, Exile, BAT).is_some());
        }
    }
}
#[test]
fn malformed_ordinals_and_different_sources_do_not_gain_graveyard_triggers() {
    for bad in [
        BACK.replace("Number$ 2", "Number$ 0"),
        BACK.replace("Number$ 2", "Number$ X"),
        BACK.replace("Player.Opponent", "Player.Active"),
        BACK.replace("Origin$ Graveyard", "Origin$ Exile"),
        ALWAYS.replace("Card.YouCtrl", "Card.YouOwn"),
        PAID.replace("FINALITY", "TIME"),
        PAID.replace("Cost$ U", "Cost$ T"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
