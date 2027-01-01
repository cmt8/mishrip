//! D-1285. See docs/rules-notes/d1285-reselect-attack.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, step,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SIGN: &str = "Name:Test Forked Path\nManaCost:0\nTypes:Artifact\nK:Flash\n\
T:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Reroute | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Reroute:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | TgtPrompt$ Choose an attacker | Attacking$ True\nOracle:Flash";
const SPIRIT: &str = "Name:Test Pale Breeze\nManaCost:2 U\nTypes:Creature Spirit\nPT:2/3\nOracle:";
const WALL: &str = "Name:Test Oak Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/5\nOracle:";
const LOCK: &str = "Name:Test Peaceful Shrine\nManaCost:3 W\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\nOracle:Creatures can't attack you.";
const WALKER: &str = "Name:Test Reed Keeper\nManaCost:5\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Clash in the Reeds\nManaCost:3\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Reed Champion\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:2/5\nOracle:";
const BREAK: &str = "Name:Test Shatter Breeze\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scenario() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SIGN, SPIRIT, WALL, LOCK, WALKER, SIEGE, BREAK], &[]),
        1285,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, "Test Pale Breeze");
    sc.card(B, Hand, "Test Forked Path");
    sc.card(C, Battlefield, "Test Peaceful Shrine");
    (sc, attacker)
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert!(!s.options().contains(&OptionDesc::Attack {
        attacker,
        defender: C
    }));
    s.pick("attack B", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.st.turn.step, Step::DeclareAttackers);
}
fn announce(s: &mut Script, attacker: ObjectId) {
    s.pass().cast("Test Forked Path").pay().pass_all();
    let sign = s.find(B, Battlefield, "Test Forked Path").unwrap();
    let text = rules_text(s.st.card_def(sign)).join(" ");
    assert!(
        text.contains("declare attackers step")
            && text.contains("reselect")
            && text.contains("attacking creature"),
        "{text}"
    );
    assert_eq!(s.who(), B);
    s.target_object(attacker);
}
fn accept(s: &mut Script, attacker: ObjectId) {
    s.pass_all();
    assert_eq!(s.who(), B);
    s.pick("reselect", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.who(), B);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker });
}

#[test]
fn the_effects_controller_redirects_damage_even_through_a_declaration_restriction() {
    let (sc, attacker) = scenario();
    let mut s = Script::new(sc.build());
    attack(&mut s, attacker);
    announce(&mut s, attacker);
    accept(&mut s, attacker);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Attack {
                attacker,
                defender: B
            },
            OptionDesc::Attack {
                attacker,
                defender: C
            }
        ]
    );
    let h = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(s.st.state_hash(), h);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut copy] {
        g.respond(Response::Pick(vec![1]));
        let combat = g.st.combat.as_ref().unwrap();
        assert_eq!(combat.attackers.len(), 1);
        assert_eq!(combat.attackers[0].defender, C);
        assert_eq!(combat.declared.len(), 1);
        assert_eq!(combat.declared[0].defender, B);
        assert!(g.st.player(B).attacked_by_this_turn.contains(&attacker));
        assert!(!g.st.player(C).attacked_by_this_turn.contains(&attacker));
        assert!(g.st.object(attacker).tapped);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(C).life, 38);
        assert_eq!(g.st.player(B).life, 40);
    }
    assert_eq!(s.count(|e| matches!(e, Event::AttackerDeclared { .. })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::AttackReselected { defender: C, .. })),
        1
    );
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(&s.events[mark..], copy.events);
}
#[test]
fn new_defender_gets_the_block_not_the_original_player() {
    let (mut sc, attacker) = scenario();
    sc.card(B, Battlefield, "Test Oak Wall");
    let blocker = sc.card(C, Battlefield, "Test Oak Wall");
    let mut s = Script::new(sc.build());
    attack(&mut s, attacker);
    announce(&mut s, attacker);
    accept(&mut s, attacker);
    s.respond(Response::Pick(vec![1])).pass_all();
    assert_eq!(s.who(), C);
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{blocker:id,..} if *id==blocker),
    );
    assert!(s.st.combat.as_ref().unwrap().attackers[0].blocked);
    s.pass_all();
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn a_walkers_controller_or_a_battles_protector_defends() {
    for siege in [false, true] {
        let (mut sc, attacker) = scenario();
        let own = sc.card(A, Battlefield, "Test Reed Keeper");
        let walker = sc.card(C, Battlefield, "Test Reed Keeper");
        for id in [own, walker] {
            sc.counters(id, CounterKind::LOYALTY, 5);
        }
        let battle = sc.card(A, Battlefield, "Test Clash in the Reeds");
        sc.counters(battle, CounterKind::DEFENSE, 4);
        let mut s = Script::new(sc.build());
        s.pick("protector", |_, o| *o == OptionDesc::Player { player: C });
        attack(&mut s, attacker);
        announce(&mut s, attacker);
        accept(&mut s, attacker);
        assert!(!s.options().contains(&OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker: own
        }));
        let choice = if siege {
            OptionDesc::AttackBattle { attacker, battle }
        } else {
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            }
        };
        s.pick("permanent", |_, o| *o == choice);
        let a = &s.st.combat.as_ref().unwrap().attackers[0];
        assert_eq!(a.defender, C);
        assert_eq!(a.battle, siege.then_some(battle));
        assert_eq!(a.planeswalker, (!siege).then_some(walker));
        s.pass_all().pass_all();
        assert_eq!(s.st.player(C).life, 40);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(
            s.st.object(battle).counters_of(CounterKind::DEFENSE),
            if siege { 2 } else { 4 }
        );
        assert_eq!(
            s.st.object(walker).counters_of(CounterKind::LOYALTY),
            if siege { 5 } else { 3 }
        );
    }
}

#[test]
fn keeping_the_destination_declining_and_losing_the_target() {
    for mode in 0..3 {
        let (mut sc, attacker) = scenario();
        sc.card(A, Hand, "Test Shatter Breeze");
        let mut s = Script::new(sc.build());
        attack(&mut s, attacker);
        announce(&mut s, attacker);
        match mode {
            0 => {
                s.pass_all()
                    .pick("no", |_, o| matches!(o, OptionDesc::Decline));
            }
            1 => {
                accept(&mut s, attacker);
                s.respond(Response::Pick(vec![0]));
            }
            _ => {
                s.cast("Test Shatter Breeze")
                    .target_object(attacker)
                    .pay()
                    .pass_all()
                    .pass_all();
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::AttackReselected { .. })),
            usize::from(mode == 1)
        );
        if mode != 2 {
            assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, B);
        }
    }
}

#[test]
fn entering_in_the_blockers_step_does_not_trigger() {
    let (sc, attacker) = scenario();
    let mut s = Script::new(sc.build());
    attack(&mut s, attacker);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    s.pass().cast("Test Forked Path").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn refuse_unhandled_fields() {
    for (old, new) in [
        ("Declare Attackers", "Declare Blockers"),
        ("Creature.attacking", "Creature"),
        ("Attacking$ True", "Attacking$ False"),
        ("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        ("Origin$ Any", "Origin$ Hand"),
    ] {
        let bad = SIGN.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
