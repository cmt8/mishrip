//! D-1135. See docs/rules-notes/d1135-other-opponent-attackers.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BANNER: &str = "Name:Test Battle Banner\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
T:Mode$ Attacks | ValidCard$ Card.AttachedBy | TriggerZones$ Battlefield | Execute$ Rally | TriggerDescription$ Text.\n\
SVar:Rally:DB$ PumpAll | ValidCards$ Creature.!TriggeredAttacker+attacking Opponent | NumAtt$ +2 | NumDef$ +1\nOracle:Whenever enchanted creature attacks, each other creature that's attacking one of your opponents gets +2/+1 until end of turn.";
const FOX: &str = "Name:Test Duel Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const WALKER: &str = "Name:Test Field Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | LifeAmount$ 1 | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Field Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Field Prize\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:3/4\nOracle:Text.";
const KILL: &str = "Name:Test Rip\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn exclude_the_triggering_attacker_and_check_the_destination_for_each_other_attacker() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BANNER, FOX, WALKER, SIEGE, KILL], &[]),
        1135,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B, C] {
        sc.library(player, "Forest", 8);
    }
    let soldiers = sc.cards(A, Battlefield, &["Test Duel Fox"; 5]);
    let banner = sc.card(C, Battlefield, "Test Battle Banner");
    sc.attach(banner, soldiers[0]);
    let walker = sc.card(B, Battlefield, "Test Field Guard");
    sc.counters(walker, CounterKind::LOYALTY, 6);
    let siege = sc.card(C, Battlefield, "Test Field Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    sc.card(A, Hand, "Test Rip");
    let mut g = Script::new(sc.build());
    g.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    let text = rules_text(g.st.card_def(banner)).join(" ");
    assert!(
        text.contains("other creatures attacking one of your opponents"),
        "{text}"
    );
    g.pass_all();
    for (i, &attacker) in soldiers.iter().enumerate() {
        g.pick("attack", |_, o| {
            *o == match i {
                0 | 1 => OptionDesc::Attack {
                    attacker,
                    defender: B,
                },
                2 => OptionDesc::Attack {
                    attacker,
                    defender: C,
                },
                3 => OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker: walker,
                },
                _ => OptionDesc::AttackBattle {
                    attacker,
                    battle: siege,
                },
            }
        });
    }
    assert_eq!(g.st.stack.len(), 1);
    assert_eq!(g.st.stack[0].controller, C);
    g.cast("Test Rip").target_object(banner).pass_all();
    assert!(g.find(C, Graveyard, "Test Battle Banner").is_some());
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    let n = g.events.len();
    for s in [&mut g, &mut saved] {
        s.pass_all();
        for (i, &id) in soldiers.iter().enumerate() {
            let c = chars(&s.st, id);
            assert_eq!(
                (c.power, c.toughness),
                if i == 1 {
                    (Some(3), Some(2))
                } else {
                    (Some(1), Some(1))
                }
            );
        }
        for _ in 0..18 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert_eq!(chars(&s.st, soldiers[1]).power, Some(3));
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(&g.events[n..], saved.events);
}
#[test]
fn malformed_attacker_references_stay_blocked() {
    for bad in [
        BANNER.replace(
            "Attacks | ValidCard$ Card.AttachedBy",
            "Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        BANNER.replace("!TriggeredAttacker", "TriggeredAttacker"),
        BANNER.replace("attacking Opponent", "attacking You"),
        BANNER.replace("attacking Opponent", "attacking Opponent+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
