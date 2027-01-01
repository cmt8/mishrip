//! D-380. See docs/rules-notes/d380-triggering-creature-types.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Grove Fox\nManaCost:0\nTypes:Creature Fox Scout\nPT:2/2\nOracle:";
const FROG: &str = "Name:Test Grove Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/2\nOracle:";
const MIMIC: &str = "Name:Test Grove Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const FOOD: &str = "Name:Test Pie\nManaCost:0\nTypes:Artifact Creature Food\nPT:2/2\nOracle:";
const SEND: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const POST: &str = "Name:Test Grove Rally\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Attacks | TriggerZones$ Battlefield | ValidCard$ Creature.YouCtrl | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +N\n\
 SVar:N:Count$Valid Creature.!TriggeredAttacker+attacking+sharesCreatureTypeWith TriggeredAttacker\nOracle:Text.";
const BELL: &str = "Name:Test Grove Rally\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ N\nSVar:N:Count$Valid Creature.YouCtrl+sharesCreatureTypeWith TriggeredCard\nOracle:Text.";

fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, FOX, FROG, MIMIC, FOOD, SEND], &[]),
        380,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Grove Rally");
    sc.card(A, Hand, "Test Retreat");
    sc
}
fn attack(sc: Scenario, ids: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        let hit = s.options().iter().position(
            |o| matches!(o, OptionDesc::Attack { attacker, defender:B } if ids.contains(attacker)),
        );
        s.respond(Response::Pick(hit.into_iter().collect()));
    }
    if ids.len() > 1 {
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order((0..ids.len()).collect()));
    }
    s
}

#[test]
fn count_creatures_once_even_if_several_types_match() {
    let mut sc = setup(POST);
    let ids = sc.cards(
        A,
        Battlefield,
        &[
            "Test Grove Fox",
            "Test Grove Fox",
            "Test Grove Frog",
            "Test Grove Mimic",
            "Test Grove Mimic",
            "Test Pie",
            "Test Pie",
        ],
    );
    let home = sc.card(A, Battlefield, "Test Grove Fox");
    let mut s = attack(sc, &ids);
    let source = s.find(A, Battlefield, "Test Grove Rally").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("other attacking creatures that share a creature type with it"),
        "{words}"
    );
    assert_eq!(s.st.stack.len(), ids.len());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        while !g.st.stack.is_empty() {
            g.pass_all();
        }
        for (&id, power) in ids.iter().zip([5, 5, 4, 6, 6, 2, 2]) {
            assert_eq!(chars(&g.st, id).power, Some(power));
        }
        assert_eq!(chars(&g.st, home).power, Some(2));
    }
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn count_at_resolution_and_keep_the_bonus_fixed_afterward() {
    let mut sc = setup(POST);
    let ids = sc.cards(A, Battlefield, &["Test Grove Fox"; 3]);
    let mut s = attack(sc, &ids);
    let first = s.st.stack[2].subject.unwrap();
    let last = s.st.stack[0].subject.unwrap();
    let other = s.st.stack[1].subject.unwrap();
    s.pass_all();
    assert_eq!(chars(&s.st, first).power, Some(4));
    s.cast("Test Retreat")
        .target_object(other)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, last).power, Some(3));
    assert_eq!(chars(&s.st, first).power, Some(4));
}

#[test]
fn the_entrant_can_count_itself_or_leave_before_resolution() {
    for left in [false, true] {
        let mut sc = setup(BELL);
        sc.turn(A, Step::PrecombatMain);
        sc.cards(
            A,
            Battlefield,
            &["Test Grove Fox", "Test Grove Mimic", "Test Grove Frog"],
        );
        sc.card(B, Battlefield, "Test Grove Fox");
        sc.card(A, Hand, "Test Grove Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Grove Fox").pay().pass_all();
        if left {
            let entered = s.st.stack[0].subject.unwrap();
            s.cast("Test Retreat")
                .target_object(entered)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if left { 42 } else { 43 });
    }
}

#[test]
fn other_means_the_attacker_even_when_the_source_is_an_enchantment() {
    let watch = POST.replace(
        "attacking+sharesCreatureTypeWith TriggeredAttacker",
        "YouCtrl",
    );
    let mut sc = setup(&watch);
    let ids = sc.cards(A, Battlefield, &["Test Grove Fox", "Test Grove Frog"]);
    let mut s = attack(sc, &ids[..1]);
    s.pass_all();
    assert_eq!(chars(&s.st, ids[0]).power, Some(3));
}

#[test]
fn unsupported_or_unbound_trigger_references_remain_blocked() {
    for bad in [
        POST.replace(
            "sharesCreatureTypeWith TriggeredAttacker",
            "sharesCreatureTypeWith TriggeredCard",
        ),
        POST.replace("!TriggeredAttacker", "!TriggeredCard"),
        BELL.replace("TriggeredCard", "TriggeredAttacker"),
        BELL.replace("YouCtrl", "YouCtrl+OppCtrl"),
        BELL.replace("YouCtrl", "Tapped"),
        BELL.replace("ChangesZone", "ChangesZoneAll"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_mana_reward_for_an_entry_uses_the_stack_and_is_optional() {
    let watch = BELL
        .replace("Execute$ Reward", "OptionalDecider$ You | Execute$ Reward")
        .replace(
            "GainLife | LifeAmount$ N",
            "Mana | Produced$ C | Amount$ N | Defined$ You",
        );
    for accept in [false, true] {
        let mut sc = setup(&watch);
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Grove Fox");
        sc.card(A, Hand, "Test Grove Fox");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Grove Rally").unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains(
                "you may add an amount of {C} equal to the number of creatures you control"
            ),
            "{words}"
        );
        s.cast("Test Grove Fox").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("mana", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(
            s.st.player(A).mana_pool.amounts[card_model::ManaType::Colorless.index()],
            if accept { 2 } else { 0 }
        );
    }
}
