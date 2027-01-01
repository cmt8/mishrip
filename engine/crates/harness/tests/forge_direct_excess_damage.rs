//! D-1629. See docs/rules-notes/d1629-direct-excess-damage.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, events::DamageTarget, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEAST: &str = "Name:Test Hill Beast\nManaCost:4\nTypes:Creature Beast\nPT:5/4\nK:Devour:2\nK:Lifelink\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Strike | TriggerDescription$ Text.\n\
SVar:Strike:DB$ DealDamage | ValidTgts$ Creature.Other | TargetMin$ 0 | TargetMax$ 1 | NumDmg$ Strength | ExcessDamage$ TargetedController\n\
SVar:Strength:Count$CardPower\nOracle:Whenever Test Hill Beast attacks, it deals damage equal to its power to up to one other target creature. Excess damage is dealt to that creature's controller instead.";
const WALL: &str = "Name:Test Hill Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/3\nOracle:";
const KILL: &str = "Name:Test Hill Collapse\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Hill Boost\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Hill Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 5 | ExcessDamage$ TargetedController | SpellDescription$ Text.\nOracle:Test Hill Bolt deals 5 damage to target creature. Excess damage is dealt to that creature's controller instead.";
fn scenario(beast: &str, bolt: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[beast, WALL, KILL, GROW, bolt], &[]),
        1629,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Hill Collapse", "Test Hill Boost", "Test Hill Bolt"],
    );
    sc
}
fn attack(touch: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = scenario(
        &if touch {
            BEAST.replace("K:Lifelink", "K:Lifelink\nK:Deathtouch")
        } else {
            BEAST.into()
        },
        BOLT,
    );
    let dealer = sc.card(A, Battlefield, "Test Hill Beast");
    let wall = sc.card(B, Battlefield, "Test Hill Wall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(dealer)).join(" ");
    assert!(
        text.contains("up to one other target creature")
            && text.contains("xcess damage is dealt to that creature's controller"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: dealer,
            defender: B,
        }
    });
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(wall)
        }]
    );
    (s, dealer, wall)
}
#[test]
fn optional_attack_damage_uses_the_dealers_latest_power_and_keywords() {
    for touch in [false, true] {
        for leaves in [false, true] {
            let (mut s, dealer, wall) = attack(touch);
            s.target_object(wall)
                .cast("Test Hill Boost")
                .target_object(dealer)
                .pay()
                .pass_all();
            if leaves {
                s.cast("Test Hill Collapse")
                    .target_object(dealer)
                    .pay()
                    .pass_all();
            }
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut replay] {
                g.pass_all();
                let lethal = if touch { 1 } else { 3 };
                assert_eq!(g.st.player(B).life, 40 - (7 - lethal) as i32);
                assert_eq!(g.st.player(A).life, 47);
                for (to, n) in [
                    (DamageTarget::Object(wall), lethal),
                    (DamageTarget::Player(B), 7 - lethal),
                ] {
                    assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target,amount,combat:false} if *source==dealer && *target==to && *amount==n)),1);
                }
            }
            assert_eq!(s.events[mark..], replay.events);
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
        }
    }
}
#[test]
fn no_damage_after_skipping_a_target_or_losing_it() {
    for skip in [false, true] {
        let (mut s, _, wall) = attack(false);
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(wall)
                .cast("Test Hill Collapse")
                .target_object(wall)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    }
}
#[test]
fn marked_damage_reduces_the_threshold_before_shield_prevention() {
    let counted = BOLT.replace("NumDmg$ 5", "NumDmg$ X").replace(
        "Oracle:",
        "SVar:X:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn\nOracle:",
    );
    for spell in [BOLT, &counted] {
        let mut sc = scenario(BEAST, spell);
        sc.cards(A, Graveyard, &["Test Hill Collapse"; 5]);
        let victim = sc.card(B, Battlefield, "Test Hill Wall");
        sc.st.objects.get_mut(&victim).unwrap().damage_marked = 1;
        sc.counters(victim, CounterKind::SHIELD, 1);
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Bolt")
            .target_object(victim)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(B).life, 37);
        assert_eq!(s.st.object(victim).damage_marked, 1);
        assert_eq!(s.st.object(victim).counters_of(CounterKind::SHIELD), 0);
    }
}
#[test]
fn require_a_single_creature_recipient_and_known_excess_instruction() {
    for bad in [
        BOLT.replace("ValidTgts$ Creature", "ValidTgts$ Any"),
        BOLT.replace("TargetedController", "TargetedOwner"),
        BOLT.replace(" | ExcessDamage$ TargetedController", ""),
        BOLT.replace("NumDmg$", "TargetMax$ 2 | NumDmg$"),
        BOLT.replace(
            "NumDmg$",
            "ExcessDamageCondition$ Card.withTrample | NumDmg$",
        ),
        BEAST.replace(
            "ExcessDamage$",
            "RememberRedirectedExcess$ True | ExcessDamage$",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
