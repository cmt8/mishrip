//! D-307. See docs/rules-notes/d307-triggered-filters.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LARK: &str = "Test Dusk Lark";
const ELF: &str = "Test Dusk Elf";
const WATCH: &str = "Test Dusk Beacon";
const BIRD: &str =
    "Name:Test Dusk Lark\nManaCost:0\nTypes:Legendary Creature Bird Scout\nPT:1/3\nOracle:";
const OTHER: &str = "Name:Test Dusk Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:";
const MOB: &str = "Name:Test Dusk Captain\nManaCost:0\nTypes:Creature Elf Warrior\nPT:2/2\nK:Mobilize:1\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "r_1_1_warrior",
    "Name:Test Dusk Recruit Token\nManaCost:no cost\nColors:red\nTypes:Creature Warrior\nPT:1/1\nOracle:",
);
const KILL: &str = "Name:Test Dusk Chill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FLY: &str = "Name:Test Dusk Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Flying | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Dusk Beacon\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Grant | TriggerDescription$ Text.\n\
 SVar:Grant:AB$ PutCounter | Cost$ GW | Defined$ TriggeredCardLKICopy | CounterType$ P1P1 | CounterNum$ Many\n\
 SVar:Many:Count$Compare Check GE1.3.1\nSVar:Check:TriggeredCard$Valid Card.Bird\nOracle:Text.";
const ENTRY: &str =
    "ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl";
const DEATH: &str =
    "ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl";
const LEAVES: &str =
    "ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature.token+YouCtrl";
const ATTACK: &str = "Attacks | ValidCard$ Creature.YouCtrl";
fn branch(event: &str, subject: &str) -> String {
    format!(
        "Name:{WATCH}\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ {event} | TriggerZones$ Battlefield | Execute$ Branch | TriggerDescription$ Text.\n\
        SVar:Branch:DB$ Branch | BranchConditionSVar$ Check | BranchConditionSVarCompare$ EQ1 | TrueSubAbility$ Heal | FalseSubAbility$ Lose\n\
        SVar:Heal:DB$ GainLife | LifeAmount$ 3\nSVar:Lose:DB$ LoseLife | LifeAmount$ 1\nSVar:Check:{subject}\nOracle:Text."
    )
}
fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, BIRD, OTHER, KILL, FLY, MOB], &[TOKEN]),
        307,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc.card(A, Battlefield, WATCH);
    sc.cards(A, Hand, &["Test Dusk Chill", "Test Dusk Wind"]);
    sc
}
fn attack(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    s
}
fn finish(s: &Script, delta: i32) {
    assert_eq!(s.st.stack.len(), 1);
    let before = s.st.player(A).life;
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(restored.st.state_hash(), s.st.state_hash());
    restored.pass_all();
    assert_eq!(restored.st.player(A).life, before + delta);
}

#[test]
fn hybrid_cost_and_conditional_quantity_use_the_entering_permanent() {
    for (name, paid, n) in [(LARK, true, 3), (ELF, true, 1), (LARK, false, 0)] {
        let mut sc = setup(GIFT);
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name).pay().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("cost", |_, o| {
            *o == if paid {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
    }
}

#[test]
fn gain_a_keyword_after_entry_then_leave_before_the_trigger_resolves() {
    let watch = branch(ENTRY, "TriggeredCard$Valid Card.withFlying");
    for (flying, left) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup(&watch);
        sc.card(A, Hand, LARK);
        let mut s = Script::new(sc.build());
        s.cast(LARK).pay().pass_all();
        if flying {
            s.cast("Test Dusk Wind").target(LARK).pass_all();
        }
        if left {
            s.cast("Test Dusk Chill").target(LARK).pass_all();
        }
        finish(&s, if flying { 3 } else { -1 });
    }
}

#[test]
fn an_attacker_that_left_is_still_the_attacker_of_its_trigger() {
    let watch = branch(ATTACK, "TriggeredAttacker$Valid Card.Legendary");
    for (name, delta) in [(LARK, 3), (ELF, -1)] {
        let mut sc = setup(&watch);
        let id = sc.card(A, Battlefield, name);
        sc.turn(A, Step::BeginningOfCombat);
        let mut s = attack(sc, id);
        s.cast("Test Dusk Chill").target(name).pass_all();
        finish(&s, delta);
    }
}
#[test]
fn dying_as_an_attacker_differs_from_dying_after_combat() {
    let watch = branch(DEATH, "TriggeredCard$Valid Creature.attacking");
    for later in [false, true] {
        let mut sc = setup(&watch);
        let id = sc.card(A, Battlefield, LARK);
        sc.turn(A, Step::BeginningOfCombat);
        let mut s = attack(sc, id);
        if later {
            for _ in 0..20 {
                if s.st.turn.step == Step::PostcombatMain {
                    break;
                }
                match s.kind() {
                    ChoiceKind::Priority => s.pass_all(),
                    ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                    other => panic!("{other:?}"),
                };
            }
            assert_eq!(s.st.turn.step, Step::PostcombatMain);
        }
        s.cast("Test Dusk Chill").target(LARK).pass_all();
        finish(&s, if later { -1 } else { 3 });
    }
}
#[test]
fn an_attacking_token_was_not_declared_but_was_attacking() {
    let watch = branch(LEAVES, "TriggeredCard$Valid Creature.attacking");
    let mut sc = setup(&watch);
    let id = sc.card(A, Battlefield, "Test Dusk Captain");
    sc.turn(A, Step::BeginningOfCombat);
    let mut s = attack(sc, id);
    s.pass_all();
    if matches!(s.kind(), ChoiceKind::ChooseDefender { .. }) {
        s.pick("opponent", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    s.cast("Test Dusk Chill")
        .target("Test Dusk Recruit Token")
        .pass_all();
    finish(&s, 3);
}
#[test]
fn two_matching_subtypes_count_once() {
    let watch = format!(
        "Name:{WATCH}\nManaCost:1\nTypes:Enchantment\nT:Mode$ {DEATH} | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
        SVar:Heal:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggeredCard$Valid Creature.Bird,Creature.Scout/Plus.1\nOracle:Text."
    );
    for (name, delta) in [(LARK, 2), (ELF, 1)] {
        let mut sc = setup(&watch);
        sc.card(A, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Chill").target(name).pass_all();
        finish(&s, delta);
    }
}
#[test]
fn unsupported_subjects_or_statuses_do_not_compile() {
    for bad in [
        branch(ENTRY, "TriggeredAttacker$Valid Card.Legendary"),
        branch(ENTRY, "TriggeredCard$Valid Creature.attacking"),
        branch(DEATH, "TriggeredCard$Valid Creature.token"),
        branch(DEATH, "TriggeredCard$Valid Creature.tapped"),
        branch(DEATH, "TriggeredCard$Valid Creature.YouOwn"),
        branch(DEATH, "TriggeredCard$Valid Creature.attacking+Other"),
        branch(
            "Phase | Phase$ Upkeep",
            "TriggeredCard$Valid Card.Legendary",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
