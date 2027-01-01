//! D-1078. The targeting spell or ability is the object at stake.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Rime Guardian\nManaCost:0\nTypes:Creature Fox\nPT:2/3\n\
T:Mode$ BecomesTarget | ValidTarget$ You,Permanent.YouCtrl+inZoneBattlefield | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ Demand | TriggerDescription$ Text.\n\
SVar:Demand:DB$ Counter | Defined$ TriggeredSourceSA | UnlessCost$ 1 | UnlessPayer$ TriggeredSourceSAController\nOracle:Text.";
const FOX: &str = "Name:Test Rime Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/4\nOracle:Text.";
const CUB: &str = "Name:Test Rime Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nOracle:Text.";
const TWO: &str = "Name:Test Twin Flakes\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ Two | SpellDescription$ Text.\n\
SVar:Two:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\nOracle:Text.";
const HIT: &str = "Name:Test Flake\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Rime Wand\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DISABLE: &str = "Name:Test Clear Wind\nManaCost:0\nTypes:Artifact\nS:Mode$ DisableTriggers | Secondary$ True | ValidTrigger$ Triggered.Ward | ValidCard$ Creature.OppCtrl+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const FILTER: &str = "You,Permanent.YouCtrl+inZoneBattlefield";
fn scene(watch: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[watch, FOX, CUB, TWO, HIT, WAND, DISABLE], &[]),
        1078,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
        sc.cards(
            p,
            Battlefield,
            &[
                "Island",
                "Island",
                "Test Rime Fox",
                "Test Rime Cub",
                "Test Rime Wand",
            ],
        );
        sc.cards(p, Hand, &["Test Twin Flakes", "Test Flake"]);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Rime Guardian");
    sc.card(B, Battlefield, "Test Clear Wind");
    Script::new(sc.build())
}
#[test]
fn a_player_target_identifies_the_right_stack_object_and_payer() {
    for pay in [true, false] {
        let mut s = scene(WATCH);
        let watcher = s.find(A, Battlefield, "Test Rime Guardian").unwrap();
        let text = rules_text(s.st.card_def(watcher)).join(" ");
        assert!(
            text.contains("you or a permanent you control")
                && text.contains("counter that spell or ability"),
            "{text}"
        );
        s.cast("Test Flake").target_player(A);
        let spell = s.st.stack[0].id;
        let view = engine_core::player_view(&s.st, B);
        let trigger = view.stack.last().unwrap();
        assert_eq!(
            (trigger.ability_of, trigger.about),
            (Some(watcher), Some(spell))
        );
        s.pass_all();
        assert_eq!(
            (s.kind(), s.who()),
            (ChoiceKind::PayToSave { at_stake: spell }, B)
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        if pay {
            s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
                .pay()
                .pass_all();
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, if pay { 19 } else { 20 });
    }
}
#[test]
fn counts_distinct_targets_including_both_a_player_and_permanent() {
    for separate in [true, false] {
        let mut s = scene(WATCH);
        let fox = s.find(A, Battlefield, "Test Rime Fox").unwrap();
        s.cast("Test Twin Flakes").target_player(A);
        if separate {
            s.target_object(fox);
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
        } else {
            s.target_player(A);
        }
        assert_eq!(s.st.stack.len(), if separate { 3 } else { 2 });
    }
}
#[test]
fn matching_activated_abilities_only_and_no_ward_identity() {
    let filter = WATCH.replace(FILTER, "Creature.Fox+YouCtrl+inZoneBattlefield");
    for (p, name, hit) in [
        (A, "Test Rime Fox", true),
        (A, "Test Rime Cub", false),
        (C, "Test Rime Fox", false),
    ] {
        let mut s = scene(&filter);
        let id = s.find(p, Battlefield, name).unwrap();
        s.activate("Test Rime Wand").target_object(id);
        assert_eq!(s.st.stack.len(), if hit { 2 } else { 1 });
        s.pass_all();
        if hit {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.object(id).damage_marked, u32::from(!hit));
        assert!(s.st.stack.is_empty());
    }
    // CR 702.21. Even identical payment text is not ward.
    let mut s = scene(&WATCH.replace(FILTER, "Card.Self"));
    let guard = s.find(A, Battlefield, "Test Rime Guardian").unwrap();
    let text = rules_text(s.st.card_def(guard)).join(" ");
    assert!(
        !text.contains("Ward") && text.contains("counter that spell or ability"),
        "{text}"
    );
    s.cast("Test Flake").target_object(guard);
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn own_and_bystander_targets_are_excluded() {
    for (by, target) in [(B, C), (A, A)] {
        let mut s = scene(WATCH);
        if by == A {
            s.pass().pass();
        }
        s.cast("Test Flake").target_player(target).pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(target).life, 19);
    }
}
#[test]
fn reject_unmodeled_guards_sources_and_zones() {
    for bad in [
        WATCH.replace("inZoneBattlefield", "inZoneHand"),
        WATCH.replace("SpellAbility.OppCtrl", "SpellAbility"),
        WATCH.replace("Execute$", "FirstTime$ True | Execute$"),
        WATCH.replace("Defined$ TriggeredSourceSA", "Defined$ TriggeredTarget"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
