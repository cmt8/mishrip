//! D-1032. Independent groups for modal sacrifices and reanimation.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Dark Tide";
const TIDE: &str = "Name:Test Dark Tide
ManaCost:0
Types:Sorcery
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Leaders GE1.2.1 | Choices$ Tide,Return
SVar:Tide:DB$ RepeatEach | ValidTgts$ Opponent | TargetMin$ 0 | TargetMax$ Seats | RepeatTargeted$ TargetedPlayer | RepeatSubAbility$ Pick | SubAbility$ Pay
SVar:Pick:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Creature.greatestPowerControlledByRemembered | ChoiceTitle$ Choose one | Mandatory$ True | Reveal$ True | RememberChosen$ True
SVar:Pay:DB$ SacrificeAll | ValidCards$ Card.IsRemembered | SubAbility$ Loss
SVar:Loss:DB$ LoseLife | Defined$ TargetedPlayer | LifeAmount$ 2 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl
SVar:Seats:PlayerCountOpponents$Amount
SVar:Leaders:Count$Valid Card.IsCommander+YouCtrl
Oracle:Text.";
const WARD: &str = "Name:Test Deep Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const KING: &str =
    "Name:Test Deep King\nManaCost:B\nTypes:Legendary Creature Merfolk\nPT:2/2\nOracle:";
const CRAB: &str = "Name:Test Cove Crab\nManaCost:1\nTypes:Creature Crab\nPT:0/2\nOracle:";
const RAY: &str = "Name:Test Cove Ray\nManaCost:2\nTypes:Creature Fish\nPT:1/1\nOracle:";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[TIDE, WARD, KING, CRAB, RAY], &[]),
        1032,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Swamp", 5);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn life(s: &Script) -> [i32; 4] {
    [A, B, C, D].map(|p| s.st.player(p).life)
}
#[test]
fn target_order_is_independent_of_choice_order_and_unselected_opponents_are_safe() {
    let mut sc = setup();
    let pair = sc.cards(B, Battlefield, &["Test Cove Ray", "Test Cove Ray"]);
    let low = sc.card(B, Battlefield, "Test Cove Crab");
    let other = sc.card(C, Battlefield, "Test Cove Crab");
    let safe = sc.card(D, Battlefield, "Test Deep King");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words
            .to_lowercase()
            .contains("any number of target opponents")
            && words.contains("greatest power")
            && words.contains("loses 2 life"),
        "{words}"
    );
    s.cast(NAME).mode(0);
    assert_eq!(s.options().len(), 3);
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(A)
    }));
    s.respond(Response::Pick(vec![1, 0])).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(
        s.options(),
        [pair[0], pair[1]].map(|card| OptionDesc::Card { card })
    );
    s.pick("ray", |_, o| *o == OptionDesc::Card { card: pair[1] });
    assert_eq!(s.who(), C);
    assert!(s.st.still_there(pair[1]));
    assert_eq!(life(&s), [40; 4]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("crab", |_, o| *o == OptionDesc::Card { card: other });
        assert!(!g.st.still_there(pair[1]) && !g.st.still_there(other));
        assert!(
            [pair[0], low, safe]
                .into_iter()
                .all(|id| g.st.still_there(id))
        );
        assert_eq!(life(g), [40, 38, 38, 40]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn empty_and_illegal_player_targets_do_not_affect_the_other_mode() {
    for opponents in [0, 1, 2] {
        let mut sc = setup();
        sc.commander(A, Battlefield, "Test Deep King");
        let fallen = sc.card(A, Graveyard, "Test Cove Crab");
        let safe = sc.card(B, Battlefield, "Test Cove Ray");
        sc.card(B, Hand, "Test Deep Veil");
        let mut s = Script::new(sc.build());
        s.cast(NAME).respond(Response::Pick(vec![0, 1]));
        s.respond(Response::Pick((0..opponents).collect()))
            .target_object(fallen)
            .pay();
        if opponents > 0 {
            s.pass().cast("Test Deep Veil").pay().pass_all();
        }
        s.pass_all();
        assert!(s.st.still_there(safe));
        assert!(s.find(A, Battlefield, "Test Cove Crab").is_some());
        assert_eq!(life(&s), [40, 40, if opponents > 1 { 38 } else { 40 }, 40]);
    }
}
#[test]
fn require_identical_player_sets_and_unconditional_loss() {
    for bad in [
        TIDE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        TIDE.replace(
            "RepeatTargeted$ TargetedPlayer",
            "RepeatPlayers$ Player.Opponent",
        ),
        TIDE.replace("PlayerCountOpponents", "PlayerCountPlayers"),
        TIDE.replace("Defined$ TargetedPlayer", "Defined$ You"),
        TIDE.replace("LifeAmount$ 2", "LifeAmount$ 2 | ConditionPresent$ Card"),
        TIDE.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
