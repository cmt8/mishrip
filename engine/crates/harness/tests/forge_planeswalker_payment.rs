//! D-1877. CR 508.1c, 603.3, 611.2a,c (2026-11-06).
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SHIELD: &str = "Name:Test Scattered Shield\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
T:Mode$ Phase | Phase$ BeginCombat | TriggerZones$ Battlefield | ValidPlayer$ Opponent | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:DB$ Effect | StaticAbilities$ Protect | UnlessCost$ 1 | UnlessPayer$ TriggeredPlayer | RememberObjects$ TriggeredPlayer\n\
SVar:Protect:Mode$ CantAttack | ValidCard$ Creature.ControlledBy Remembered | Target$ Ajani.YouCtrl | Description$ Text.\n\
A:AB$ Draw | Cost$ AddCounter<1/LOYALTY> | NumCards$ 1 | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const SCOUT: &str = "Name:Test Scattered Scout\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ARCHER: &str = "Name:Test Scattered Archer\nManaCost:1\nTypes:Legendary Planeswalker Nissa\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Scattered Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/1\nK:Haste\nK:Flash\nOracle:Flash, haste";
const BREAK: &str = "Name:Test Scattered Fragments\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Planeswalker | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Scattered Battle\nManaCost:1\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Scattered Tree\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/2\nOracle:";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SHIELD, SCOUT, ARCHER, BEAR, BREAK, SIEGE], &[]),
        1877,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(B, Battlefield, "Test Scattered Shield");
    sc.counters(source, K::LOYALTY, 4);
    sc
}
#[test]
fn one_opponent_may_pay_once_for_all_attackers_and_only_the_matching_planeswalkers() {
    let mut sc = scene(A);
    let land = sc.card(A, Battlefield, "Forest");
    let attacker = sc.card(A, Battlefield, "Test Scattered Bear");
    let protected = sc.card(B, Battlefield, "Test Scattered Scout");
    let other = sc.card(B, Battlefield, "Test Scattered Archer");
    let third = sc.card(C, Battlefield, "Test Scattered Scout");
    for pw in [protected, other, third] {
        sc.counters(pw, K::LOYALTY, 3);
    }
    let battle = sc.card(C, Battlefield, "Test Scattered Battle");
    sc.counters(battle, K::DEFENSE, 3);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    let source = s.find(B, Battlefield, "Test Scattered Shield").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Ajani planeswalkers you control this turn") && text.contains("{1}"),
        "{text}"
    );
    s.pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
    let saved = save_json(&s.st);
    for pays in [true, false] {
        let mut g = Script::new(load_json(&saved).unwrap());
        if pays {
            g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        } else {
            g.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(g.st.object(land).tapped, pays);
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        for (planeswalker, allowed) in [
            (source, pays),
            (protected, pays),
            (other, true),
            (third, true),
        ] {
            assert_eq!(
                g.options().contains(&OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker
                }),
                allowed
            );
        }
        for defender in [B, C] {
            assert!(
                g.options()
                    .contains(&OptionDesc::Attack { attacker, defender })
            );
        }
        assert!(
            g.options()
                .contains(&OptionDesc::AttackBattle { attacker, battle })
        );
    }
}
#[test]
fn losing_the_source_does_not_end_the_restriction_and_new_attackers_count() {
    let mut sc = scene(A);
    let protected = sc.card(B, Battlefield, "Test Scattered Scout");
    sc.counters(protected, K::LOYALTY, 3);
    sc.cards(
        A,
        Hand,
        &["Test Scattered Fragments", "Test Scattered Bear"],
    );
    let mut s = Script::new(sc.build());
    let source = s.find(B, Battlefield, "Test Scattered Shield").unwrap();
    s.pass_all()
        .cast("Test Scattered Fragments")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.lasting.len(), 1);
    s.cast("Test Scattered Bear").pass_all().pass_all();
    let attacker = s.find(A, Battlefield, "Test Scattered Bear").unwrap();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    let attack = OptionDesc::AttackPlaneswalker {
        attacker,
        planeswalker: protected,
    };
    assert!(!s.options().contains(&attack));
    s.respond(Response::Pick(vec![]));
    for _ in 0..75 {
        if s.kind() == ChoiceKind::DeclareAttackers && s.st.turn.active == A {
            break;
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        } else {
            s.pass_all();
        }
    }
    assert!(s.st.lasting.is_empty());
    assert!(s.options().contains(&attack));
}
#[test]
fn own_combat_and_unsupported_restrictions() {
    let mut s = Script::new(scene(B).build());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    for bad in [
        SHIELD.replace("ValidPlayer$ Opponent", "ValidPlayer$ You"),
        SHIELD.replace("BeginCombat", "Upkeep"),
        SHIELD.replace("Ajani.YouCtrl", "Nissa.YouCtrl"),
        SHIELD.replace("Ajani.YouCtrl", "Ajani"),
        SHIELD.replace("Creature.ControlledBy Remembered", "Creature"),
        SHIELD.replace("UnlessPayer$ TriggeredPlayer", "UnlessPayer$ You"),
        SHIELD.replace("DB$ Effect", "DB$ Effect | Duration$ UntilYourNextTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
