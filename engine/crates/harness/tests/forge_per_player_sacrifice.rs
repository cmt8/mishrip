//! D-1180. APNAP choices for different rounded amounts before one event.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOLL: &str = "Name:Test Harbor Toll\nManaCost:0\nTypes:Instant\nK:Ascend\n\
A:SP$ Sacrifice | SacValid$ Creature | Defined$ Player.Opponent | ConditionCheckSVar$ Has | ConditionSVarCompare$ EQ0 | SubAbility$ Share | SpellDescription$ Text.\n\
SVar:Share:DB$ RepeatEach | RepeatPlayers$ Opponent | ConditionCheckSVar$ Has | ConditionSVarCompare$ EQ1 | RepeatSubAbility$ Offer\n\
SVar:Offer:DB$ Sacrifice | Amount$ Part | SacValid$ Creature | Defined$ Remembered\n\
SVar:Has:Count$Blessing.1.0\nSVar:Part:Count$Valid Creature.RememberedPlayerCtrl/HalfUp\nOracle:Text.";
const HOST: &str = "Name:Test Harbor Regent\nManaCost:0\nTypes:Creature God\nPT:2/3\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Share | TriggerDescription$ Text.\n\
SVar:Share:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Offer\n\
SVar:Offer:DB$ Sacrifice | Amount$ Part | SacValid$ Creature.nonGod | Defined$ Remembered\n\
SVar:Part:Count$Valid Creature.nonGod+RememberedPlayerCtrl/HalfDown\n\
T:Mode$ Sacrificed | ValidCard$ Creature.Other | ValidPlayer$ Player | Execute$ Reward | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Reward:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const OTTER: &str =
    "Name:Test Harbor Otter\nManaCost:1\nTypes:Creature Otter\nPT:1/1\nOracle:Text.";
const SAFE: &str = "Name:Test Harbor Spirit\nManaCost:1\nTypes:Creature Spirit\nPT:1/1\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TOLL, HOST, OTTER, SAFE], &[]),
        1180,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn require(s: &Script, p: PlayerId, n: usize) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, p));
    assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
}
#[test]
fn ascend_switches_the_count_for_each_opponent_without_sacrificing_twice() {
    for lands in [8, 9] {
        let mut sc = setup();
        for _ in 0..lands {
            sc.card(A, Battlefield, "Forest");
        }
        let caster = sc.card(A, Battlefield, "Test Harbor Otter");
        let toll = sc.card(A, Hand, "Test Harbor Toll");
        sc.cards(B, Battlefield, &["Test Harbor Otter"; 3]);
        sc.cards(C, Battlefield, &["Test Harbor Otter"; 5]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(toll)).join(" ");
        assert!(
            text.contains("half the creatures they control, rounded up"),
            "{text}"
        );
        s.cast("Test Harbor Toll").pass_all();
        let (b, c) = if lands == 9 { (2, 3) } else { (1, 1) };
        require(&s, B, b);
        s.respond(Response::Pick((0..b).collect()));
        assert!(s.st.zones.list(Graveyard, B).is_empty());
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut loaded] {
            require(t, C, c);
            t.respond(Response::Pick((0..c).collect()))
                .keep_graveyard_order();
            assert_eq!(t.st.zones.list(Graveyard, B).len(), b);
            assert_eq!(t.st.zones.list(Graveyard, C).len(), c);
            assert!(t.st.still_there(caster));
            assert!(t.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn count_before_filtering_illegal_choices_skip_zeros_and_trigger_on_actual_sacrifices() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Harbor Regent");
    sc.cards(A, Battlefield, &["Test Harbor Otter"; 3]);
    sc.card(B, Battlefield, "Test Harbor Otter");
    sc.cards(C, Battlefield, &["Test Harbor Spirit"; 2]);
    sc.cards(C, Battlefield, &["Test Harbor Otter"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Regent").pass_all().pass_all();
    let source = s.find(A, Battlefield, "Test Harbor Regent").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("half the non-God creatures they control, rounded down"),
        "{text}"
    );
    require(&s, A, 1);
    assert!(!s.options().contains(&OptionDesc::Card { card: source }));
    s.respond(Response::Pick(vec![0]));
    require(&s, C, 2);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 1);
    assert!(s.st.zones.list(Graveyard, B).is_empty());
    assert_eq!(s.st.zones.list(Graveyard, C).len(), 2);
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(chars(&s.st, source).power, Some(5));
}
#[test]
fn reject_unrelated_players_and_unsupported_rounding() {
    for bad in [
        HOST.replace("Defined$ Remembered", "Defined$ You"),
        HOST.replace("HalfDown", "ThirdUp"),
        HOST.replace("RememberedPlayerCtrl", "RememberedPlayerOwn"),
        HOST.replace("RepeatPlayers$ Player", "RepeatPlayers$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
