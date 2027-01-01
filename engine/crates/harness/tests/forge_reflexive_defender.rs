//! D-983. See docs/rules-notes/d983-reflexive-defender.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const D: PlayerId = PlayerId(2);
const KNIGHT: &str = "Name:Test Snow Lantern\nManaCost:0\nTypes:Creature Knight\nPT:3/4\n\
 T:Mode$ Attacks | ValidCard$ Creature.Self | Execute$ Charge | TriggerDescription$ Text.\n\
 SVar:Charge:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | RememberAmount$ True | SubAbility$ Light\n\
 SVar:Light:DB$ ImmediateTrigger | Execute$ Glow | TriggerAmount$ Count$RememberedNumber | SubAbility$ Close | TriggerDescription$ Text.\n\
 SVar:Glow:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.ControlledBy Spawner>TriggeredDefendingPlayer+powerLTSize | Duration$ UntilHostLeavesPlay\n\
 SVar:Close:DB$ Cleanup | ClearRemembered$ True\nSVar:Size:Count$CardPower\n\
 Oracle:Whenever this creature attacks, put a +1/+1 counter on it. When you do, exile target creature defending player controls with power less than this creature's power until this creature leaves the battlefield.";
const WALKER: &str = "Name:Test Snow Guest\nManaCost:0\nTypes:Legendary Planeswalker Frost\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Snow Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const BEAR: &str = "Name:Test Snow Bear\nManaCost:0\nTypes:Creature Bear\nPT:4/4\nOracle:";
const SHADE: &str =
    "Name:Test Snow Shade\nManaCost:0\nTypes:Creature Shade\nPT:1/1\nK:Shroud\nOracle:Shroud";
const BOOST: &str = "Name:Test Snow Gust\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Snow Melt\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Snow Steal\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Snow End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack(walker: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[KNIGHT, WALKER, FOX, BEAR, SHADE, BOOST, FADE, TAKE, KILL],
            &[],
        ),
        983,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, D] {
        sc.library(p, "Forest", 5);
    }
    let knight = sc.card(A, Battlefield, "Test Snow Lantern");
    let fox = sc.card(B, Battlefield, "Test Snow Fox");
    sc.card(B, Battlefield, "Test Snow Bear");
    sc.card(B, Battlefield, "Test Snow Shade");
    sc.card(D, Battlefield, "Test Snow Fox");
    let guest = sc.card(B, Battlefield, "Test Snow Guest");
    sc.counters(guest, C::LOYALTY, 4);
    sc.cards(
        A,
        Hand,
        &[
            "Test Snow Gust",
            "Test Snow Melt",
            "Test Snow Steal",
            "Test Snow End",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(knight)).join(" ");
    assert!(
        text.contains(
            "target creature defending player controls with power less than this creature's power"
        ),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        if walker {
            matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==guest)
        } else {
            *o == OptionDesc::Attack {
                attacker: knight,
                defender: B,
            }
        }
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.st.object(knight).counters_of(C::PlusOne), 1);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(fox)
        }]
    );
    s.target_object(fox);
    (s, knight, fox)
}
#[test]
fn defending_player_is_fixed_by_the_parent_event_and_the_target_returns_on_departure() {
    for walker in [false, true] {
        let (mut s, knight, _) = attack(walker);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.find(B, Exile, "Test Snow Fox").is_some());
            assert!(g.find(D, Battlefield, "Test Snow Fox").is_some());
            g.cast("Test Snow End")
                .target_object(knight)
                .pay()
                .pass_all();
            assert!(g.find(B, Battlefield, "Test Snow Fox").is_some());
            assert!(g.find(B, Exile, "Test Snow Fox").is_none());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn changing_either_power_or_control_or_ending_the_duration_stops_exile() {
    for (spell, on_attacker) in [
        ("Test Snow Gust", false),
        ("Test Snow Melt", true),
        ("Test Snow Steal", false),
        ("Test Snow End", true),
    ] {
        let (mut s, knight, fox) = attack(false);
        s.cast(spell)
            .target_object(if on_attacker { knight } else { fox })
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(fox).zone, Battlefield, "{spell}");
    }
}
#[test]
fn unrelated_events_and_comparisons_remain_blocked() {
    for bad in [
        KNIGHT.replace(
            "Attacks | ValidCard$ Creature.Self",
            "ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self",
        ),
        KNIGHT.replace("Creature.Self", "Creature.YouCtrl"),
        KNIGHT.replace("Count$CardPower", "Count$CardToughness"),
        KNIGHT.replace("powerLTSize", "powerLESize"),
        KNIGHT.replace("Spawner>", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
