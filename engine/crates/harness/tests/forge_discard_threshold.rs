//! D-1063. Draw first and then check the graveyard before discarding.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOUSE: &str = "Name:Test Mist Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/1\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Loot | TriggerDescription$ Text.\n\
SVar:Loot:DB$ Draw | SubAbility$ Check\n\
SVar:Check:DB$ Discard | Mode$ TgtChoose | ConditionCheckSVar$ N | ConditionSVarCompare$ LE3\n\
SVar:N:Count$ValidGraveyard Card.YouOwn\n\
Oracle:Whenever Test Mist Mouse deals combat damage to a player, draw a card. Then discard a card unless there are four or more cards in your graveyard.";
const MILL: &str = "Name:Test Mist Drop\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player mills a card.";
#[test]
fn the_graveyard_count_is_checked_as_the_discard_instruction_resolves() {
    for (n, respond, discard) in [(3, false, true), (4, false, false), (3, true, false)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[MOUSE, MILL], &[]),
            1063,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        sc.cards(A, Graveyard, &vec!["Island"; n]);
        sc.cards(B, Graveyard, &["Swamp"; 6]);
        sc.card(A, Hand, "Mountain");
        sc.card(B, Hand, "Test Mist Drop");
        let attacker = sc.card(A, Battlefield, "Test Mist Mouse");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            words.contains("unless there are four or more cards in your graveyard"),
            "{words}"
        );
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        for _ in 0..20 {
            if s.st.turn.step == Step::CombatDamage && s.kind() == ChoiceKind::Priority {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                    s.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(s.st.stack.len(), 1);
        if respond {
            s.pass().cast("Test Mist Drop").target_player(A).pass_all();
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
        if discard {
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.pick(
                "discard the drawn card",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Hand, A).len(), if discard { 1 } else { 2 });
        assert_eq!(s.st.zones.list(Graveyard, A).len(), 4);
    }
}
#[test]
fn reject_a_different_comparison_or_a_different_players_graveyard() {
    for bad in [
        MOUSE.replace("LE3", "GE3"),
        MOUSE.replace("LE3", "EQ3"),
        MOUSE.replace("Card.YouOwn", "Card.OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
