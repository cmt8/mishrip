//! D-1089. A mana trigger reads one physical commander's cast count.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HALL: &str = "Name:Test River College\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ 1 T | Produced$ Any | Amount$ 1 | TriggersWhenSpent$ Paid | SpellDescription$ Text.\n\
SVar:Paid:Mode$ SpellCast | ValidCard$ Card.IsCommander+YouOwn | ValidActivatingPlayer$ You | Execute$ Study | TriggerDescription$ Text.\n\
SVar:Study:DB$ Scry | ScryNum$ N\n\
SVar:N:TriggeredCard$CommanderCastFromCommandZone\nOracle:{T}: Add {C}.\\n{1}, {T}: Add one mana of any color. When you spend this mana to cast your commander, scry X, where X is the number of times it's been cast from the command zone this game.";
const FIRST: &str = "Name:Test River Captain\nManaCost:G\nTypes:Legendary Creature Human\nPT:1/1\nK:Partner\nK:Flash\nOracle:Partner\\nFlash";
const SECOND: &str = "Name:Test River Guide\nManaCost:0\nTypes:Legendary Creature Human\nPT:1/1\nK:Partner\nK:Flash\nOracle:Partner\\nFlash";
const COUNTER: &str = "Name:Test River Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HALL, FIRST, SECOND, COUNTER], &[]),
        1089,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Plains", "Test River College"]);
    sc
}
fn first(s: &mut Script) {
    s.tap("Plains", ManaType::White)
        .tap("Test River College", ManaType::Green)
        .pay()
        .cast("Test River Captain")
        .pay();
}
#[test]
fn count_the_just_cast_commander_and_exclude_their_partner() {
    let mut sc = board();
    sc.commander(A, Command, "Test River Captain");
    sc.commander(A, Command, "Test River Guide");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test River College").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("When you spend this mana to cast your commander, scry X")
            && text.contains("times that commander has been cast from the command zone"),
        "{text}"
    );
    s.cast("Test River Guide").pass_all();
    first(&mut s);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert_eq!(s.options().len(), 1);
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.find(A, Battlefield, "Test River Captain").is_some());
}
#[test]
fn read_the_same_card_after_a_counter_and_flash_recast_before_resolution() {
    let mut sc = board();
    sc.commander(A, Command, "Test River Captain");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.card(A, Hand, "Test River Halt");
    let mut s = Script::new(sc.build());
    first(&mut s);
    s.cast("Test River Halt")
        .target("Test River Captain")
        .pass_all();
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.stack.len(), 1);
    let mut restore = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut restore] {
        g.cast("Test River Captain").pay().pass_all().pass_all();
        assert_eq!(g.kind(), ChoiceKind::ScryBottom);
        assert_eq!(g.options().len(), 2);
        g.respond(Response::Pick(vec![0]));
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(&s.events[start..], &restore.events);
    assert_eq!(s.st.state_hash(), restore.st.state_hash());
}
#[test]
fn casting_from_hand_only_triggers_for_a_commander_and_zero_is_not_a_scry() {
    for commander in [true, false] {
        let mut sc = board();
        if commander {
            sc.commander(A, Hand, "Test River Captain");
        } else {
            sc.card(A, Hand, "Test River Captain");
        }
        let mut s = Script::new(sc.build());
        first(&mut s);
        assert_eq!(s.st.stack.len(), if commander { 2 } else { 1 });
        if commander {
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Scried { .. })), 0);
        assert!(s.find(A, Battlefield, "Test River Captain").is_some());
    }
}
#[test]
fn reject_unbound_card_counts_and_unknown_expressions() {
    for bad in [
        HALL.replace("Card.IsCommander+YouOwn", "Card"),
        HALL.replace("Card.IsCommander+YouOwn", "Creature"),
        HALL.replace(
            "TriggeredCard$CommanderCastFromCommandZone",
            "TriggeredCard$CommanderCastFromHand",
        ),
        HALL.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
