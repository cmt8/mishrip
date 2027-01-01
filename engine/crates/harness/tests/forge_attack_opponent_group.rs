//! D-2113. See docs/rules-notes/d2113-attack-opponent-group.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FLAG: &str = "Name:Test River Horn\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ AttackersDeclared | TriggerZones$ Battlefield | Execute$ Boost | TriggerDescription$ Text.\n\
 SVar:Boost:AB$ PumpAll | Cost$ G | ValidCards$ Creature.attacking Opponent,Creature.attacking Valid Planeswalker.OppCtrl | NumAtt$ +3\n\
 Oracle:Whenever one or more creatures attack, you may pay {G}. If you do, creatures attacking your opponents and/or planeswalkers they control get +3/+0 until end of turn.";
const RAIDER: &str = "Name:Test Swift Runner\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const WALKER: &str = "Name:Test Harbor Watch\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Harbor Battle\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Harbor Prize\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
const ROUT: &str = "Name:Test Remove\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(controller: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FLAG, RAIDER, WALKER, SIEGE, ROUT], &[]),
        2113,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(controller, Battlefield, &["Test River Horn", "Forest"]);
    sc.card(A, Hand, "Test Remove");
    sc
}
#[test]
fn one_payment_on_an_opponents_turn_affects_only_the_named_destinations() {
    let mut sc = scene(C);
    let attackers = sc.cards(A, Battlefield, &["Test Swift Runner"; 5]);
    let watcher = sc.card(B, Battlefield, "Test Harbor Watch");
    let own = sc.card(C, Battlefield, "Test Harbor Watch");
    for id in [watcher, own] {
        sc.counters(id, CounterKind::LOYALTY, 3);
    }
    let battle = sc.card(C, Battlefield, "Test Harbor Battle");
    sc.counters(battle, CounterKind::DEFENSE, 5);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    let source = s.find(C, Battlefield, "Test River Horn").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("planeswalkers they control") && text.contains("may pay"),
        "{text}"
    );
    s.pass_all();
    for (i, &id) in attackers.iter().enumerate() {
        s.pick("attack", |_, o| match o {
            OptionDesc::Attack { attacker, defender } => {
                *attacker == id && matches!((i, *defender), (0, B) | (1, C))
            }
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
                ..
            } => {
                *attacker == id
                    && ((i == 2 && *planeswalker == watcher) || (i == 3 && *planeswalker == own))
            }
            OptionDesc::AttackBattle {
                attacker,
                battle: b,
                ..
            } => *attacker == id && i == 4 && *b == battle,
            _ => false,
        });
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), C);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        for (&id, power) in attackers.iter().zip([5, 2, 5, 2, 2]) {
            assert_eq!(chars(&g.st, id).power, Some(power));
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn decline_or_walker_removal_prevents_the_bonus() {
    for remove in [true, false] {
        let mut sc = scene(A);
        let attacker = sc.card(A, Battlefield, "Test Swift Runner");
        let watcher = sc.card(B, Battlefield, "Test Harbor Watch");
        sc.counters(watcher, CounterKind::LOYALTY, 3);
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==watcher));
        if remove {
            s.cast("Test Remove").target_object(watcher).pass_all();
        }
        s.pass_all()
            .pick("price", |_, o| {
                *o == if remove {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pay();
        assert_eq!(chars(&s.st, attacker).power, Some(2));
    }
}
#[test]
fn do_not_drop_other_controller_or_destination_filters() {
    for bad in [
        FLAG.replace("Planeswalker.OppCtrl", "Planeswalker.YouCtrl"),
        FLAG.replace(
            "Creature.attacking Opponent",
            "Creature.attacking Opponent+YouCtrl",
        ),
        FLAG.replace("Planeswalker.OppCtrl", "Battle.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
