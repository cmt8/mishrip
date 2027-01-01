//! D-1740. Exchange control of a permanent and a spell on the stack.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Spell Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/2\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | OptionalDecider$ You | Execute$ Switch | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Switch:DB$ ControlSpell | Mode$ Exchange | Defined$ TriggeredSpellAbility | Remember$ True | SubAbility$ Redirect\n\
SVar:Redirect:DB$ ChangeTargets | Defined$ TriggeredSpellAbility | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE2 | SubAbility$ Clean\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SPARK: &str = "Name:Test Flutter\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Opponent | NumDmg$ 2 | SubAbility$ More\nSVar:More:DB$ Draw\nOracle:Text.";
const COUNTER: &str = "Name:Test Fold\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Whip\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Feather\nManaCost:0\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BEAM: &str = "Name:Test Shiny Stone\nManaCost:0\nTypes:Artifact\nOracle:";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, SPARK, COUNTER, KILL, DRAW, BEAM], &[]),
        1740,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    let fox = sc.card(B, Battlefield, "Test Spell Fox");
    (sc, fox)
}
fn decide(s: &mut Script, swap: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
    s.pick("choose exchange", |_, o| {
        *o == if swap {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn no_targets_are_needed_to_take_a_permanent_spell() {
    for swap in [false, true] {
        let (mut sc, fox) = scene();
        sc.card(A, Hand, "Test Shiny Stone");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(fox)).join(" ");
        assert!(
            text.contains("exchange control") && text.contains("new targets"),
            "{text}"
        );
        s.cast("Test Shiny Stone").pass_all();
        decide(&mut s, swap);
        let (now, caster) = if swap { (A, B) } else { (B, A) };
        assert_eq!(controller_of(&s.st, fox), now);
        let spell = s.st.stack[0].id;
        assert_eq!(s.st.stack_object(spell).unwrap().controller, caster);
        assert_eq!(s.st.object(spell).arrived.cast.unwrap().by, A);
        assert_eq!(s.st.object(spell).owner, A);
        s.pass_all();
        let stone = s.find(A, Battlefield, "Test Shiny Stone").unwrap();
        assert_eq!(controller_of(&s.st, stone), caster);
    }
}
#[test]
fn another_exchange_changes_the_recipients_but_not_the_original_decision_maker() {
    let (mut sc, fox) = scene();
    sc.card(A, Hand, "Test Flutter");
    sc.card(C, Hand, "Test Feather");
    let mut s = Script::new(sc.build());
    s.cast("Test Flutter").target_player(B).pay();
    let spell = s.st.stack[0].id;
    s.pass().pass().cast("Test Feather").pass_all();
    decide(&mut s, true);
    assert_eq!(controller_of(&s.st, fox), C);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 43);
    decide(&mut s, true);
    assert_eq!(controller_of(&s.st, fox), A);
    assert_eq!(s.st.stack_object(spell).unwrap().controller, C);
    assert_eq!(
        s.kind(),
        ChoiceKind::NewTarget {
            object: spell,
            slot: 0
        }
    );
    assert_eq!(s.who(), B);
    assert!(player_view(&s.st, C).decision.is_none());
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(C)
    }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_player(A).pass_all();
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.zones.list(Hand, C).len(), 1);
        assert!(g.find(A, Graveyard, "Test Flutter").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn same_controller_or_missing_object_prevents_both_exchange_and_redirection() {
    for reply in ["Test Feather", "Test Fold", "Test Whip"] {
        let (mut sc, fox) = scene();
        sc.card(A, Hand, "Test Flutter");
        sc.card(if reply == "Test Feather" { A } else { B }, Hand, reply);
        let mut s = Script::new(sc.build());
        s.cast("Test Flutter").target_player(B).pay();
        let spell = s.st.stack[0].id;
        match reply {
            "Test Feather" => {
                s.cast(reply).pass_all();
                decide(&mut s, true);
                s.pass_all();
            }
            "Test Fold" => {
                s.pass().cast(reply).target_object(spell).pay().pass_all();
            }
            _ => {
                s.pass().cast(reply).target_object(fox).pay().pass_all();
            }
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if reply == "Test Fold" {
            assert_eq!(controller_of(&s.st, fox), B);
            assert!(s.st.stack.is_empty());
        } else {
            assert_eq!(s.st.stack_object(spell).unwrap().controller, A);
            s.pass_all();
            assert_eq!(
                s.st.player(B).life,
                if reply == "Test Feather" { 41 } else { 38 }
            );
        }
    }
}
#[test]
fn unsupported_exchange_and_retarget_chains_stay_blocked() {
    for bad in [
        FOX.replace("GE2", "GE1"),
        FOX.replace("Remember$ True", "Remember$ False"),
        FOX.replace("Optional$ True", "Optional$ False"),
        FOX.replace("TriggeredSpellAbility", "Targeted"),
        FOX.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        FOX.replace("OptionalDecider$ You | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2201. CR 608.2h. A spell remains the subject even if another
// trigger gives an opponent control of it before the damage.
#[test]
fn targeting_spell_controller_is_checked_on_resolution_or_when_it_left() {
    let hound = "Name:Test Spark Hound\nManaCost:R\nTypes:Creature Dog\nPT:1/2\n\
        T:Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ Spell | TriggerZones$ Battlefield | Execute$ Snap\n\
        SVar:Snap:DB$ DealDamage | Defined$ TriggeredSourceController | NumDmg$ 2\nOracle:When a spell targets this Dog, it deals 2 damage to that spell's controller.";
    // D-2211. Preserve the explicit reference and reject scripts
    // that cannot account for it or another player.
    for bad in [
        hound.replace("Defined$ TriggeredSourceController", "Defined$ You"),
        format!("{hound} The defending player gains 1 life."),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|reason| reason == "oracle:another player"),
            "{bad}"
        );
    }
    let staff = "Name:Test Chilly Rod\nManaCost:1\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature\nOracle:Text.";
    for (exchange, counter) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[hound, staff, FOX, KILL, COUNTER], &[]),
            2201,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
        }
        let animal = sc.card(A, Battlefield, "Test Spark Hound");
        sc.card(A, Battlefield, "Test Chilly Rod");
        if exchange {
            sc.card(B, Battlefield, "Test Spell Fox");
        }
        sc.card(A, Hand, "Test Whip");
        sc.card(A, Hand, "Test Fold");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(animal)).join(" ");
        assert!(
            words.contains("damage to that spell's controller"),
            "{words}"
        );
        s.activate("Test Chilly Rod").target_object(animal).pay();
        assert_eq!(s.st.stack.len(), 1, "an ability is not a spell");
        s.pass_all().cast("Test Whip").target_object(animal).pay();
        let spell = s.st.stack[0].id;
        if exchange {
            s.pass_all();
            decide(&mut s, true);
            assert_eq!(
                s.kind(),
                ChoiceKind::NewTarget {
                    object: spell,
                    slot: 0
                }
            );
            s.target_object(animal);
        }
        if counter {
            s.cast("Test Fold").target_object(spell).pay().pass_all();
            assert!(s.st.stack_object(spell).is_none());
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, if exchange { 40 } else { 38 });
            assert_eq!(g.st.player(B).life, if exchange { 38 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
    assert!(
        !forge_test_blockers(&hound.replace("ValidSource$ Spell", "ValidSource$ SpellAbility"))
            .is_empty()
    );
}
