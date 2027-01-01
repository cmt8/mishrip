//! D-696. Repeated, untargeted instructions from a loyalty ability.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CULL: &str = "Name:Test Shade Judge\nManaCost:3 B\nTypes:Legendary Planeswalker Liliana\nLoyalty:5\n\
A:AB$ RepeatEach | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | RepeatPlayers$ Opponent | RepeatSubAbility$ Find | SubAbility$ Collect | SpellDescription$ Text.\n\
SVar:Find:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | ChoiceTitle$ Pick one | Mandatory$ True | Reveal$ True | RememberChosen$ True\n\
SVar:Collect:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\nOracle:Text.";
const CALL: &str = "Name:Test Tollkeeper\nManaCost:4 B\nTypes:Legendary Planeswalker Liliana\nLoyalty:8\n\
A:AB$ Repeat | Cost$ SubCounter<8/LOYALTY> | Planeswalker$ True | Ultimate$ True | RepeatSubAbility$ Offer | MaxRepeat$ 7 | SpellDescription$ Text.\n\
SVar:Offer:DB$ Discard | Defined$ Player.Opponent | Mode$ TgtChoose | Optional$ True | RememberDiscardingPlayers$ True | SubAbility$ Miss\n\
SVar:Miss:DB$ LoseLife | Defined$ Opponent.!IsRemembered | LifeAmount$ 3 | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\nOracle:Text.";
const BAT: &str =
    "Name:Test Shade Bat\nManaCost:1 B\nTypes:Creature Bat\nPT:2/1\nK:Shroud\nOracle:Text.";
const IMP: &str = "Name:Test Shade Imp\nManaCost:B\nTypes:Creature Imp\nPT:1/1\nOracle:Text.";

fn scene(name: &str, n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CULL, CALL, BAT, IMP], &[]),
        696,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let walker = sc.card(A, Battlefield, name);
    sc.counters(walker, CounterKind::LOYALTY, n);
    sc
}
#[test]
fn each_opponent_breaks_their_own_power_tie_before_any_sacrifice() {
    let mut sc = scene("Test Shade Judge", 5);
    let mine = sc.card(A, Battlefield, "Test Shade Bat");
    let first = sc.cards(
        B,
        Battlefield,
        &["Test Shade Bat", "Test Shade Imp", "Test Shade Bat"],
    );
    let second = sc.card(C, Battlefield, "Test Shade Imp");
    let mut s = Script::new(sc.build());
    s.activate("Test Shade Judge").pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: first[0] },
            OptionDesc::Card { card: first[2] }
        ]
    );
    s.respond(Response::Pick(vec![1]));
    assert!(s.st.still_there(first[2]));
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), &[OptionDesc::Card { card: second }]);
    s.respond(Response::Pick(vec![0]));
    for id in [first[0], first[1], mine] {
        assert!(s.st.still_there(id));
    }
    assert!(!s.st.still_there(first[2]) && !s.st.still_there(second));
}

fn pay(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::DiscardOrLose { cards: 1, life: 3 });
    s.pick("pay?", |_, opt| {
        *opt == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
    if yes {
        s.respond(Response::Pick(vec![0]));
    }
}
#[test]
fn seven_rounds_recheck_hands_and_forget_last_rounds_payers_even_after_reload() {
    let mut sc = scene("Test Tollkeeper", 8);
    sc.cards(B, Hand, &["Mountain", "Swamp"]);
    sc.card(C, Hand, "Island");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Tollkeeper").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert_eq!(text.matches("may discard a card").count(), 1, "{text}");
    assert!(
        text.contains("Repeat this process six more times"),
        "{text}"
    );
    s.activate("Test Tollkeeper").pass_all();
    assert!(s.find(A, Graveyard, "Test Tollkeeper").is_some());
    pay(&mut s, B, true);
    assert!(
        s.find(B, Hand, "Mountain").is_some(),
        "the first choice is pending"
    );
    pay(&mut s, C, false);
    assert_eq!(s.st.player(C).life, 37);
    pay(&mut s, B, false);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, C, true);
        pay(g, B, true);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.player(B).life, 25);
        assert_eq!(g.st.player(C).life, 22);
        assert!(g.find(B, Graveyard, "Swamp").is_some());
        assert!(g.find(C, Graveyard, "Island").is_some());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn invalid_repeat_and_sacrifice_conditions_are_rejected() {
    for script in [
        CALL.replace("MaxRepeat$ 7", "MaxRepeat$ 0"),
        CALL.replace("MaxRepeat$ 7", "MaxRepeat$ 9999999"),
        CALL.replace("Optional$ True", "Optional$ False"),
        CALL.replace("Opponent.!IsRemembered", "Opponent.IsRemembered"),
        CALL.replace("LifeAmount$ 3", "LifeAmount$ X"),
        CALL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        CULL.replace("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        CULL.replace("Mandatory$ True", "Mandatory$ False"),
        CULL.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
