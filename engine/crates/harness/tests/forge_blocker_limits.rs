//! D-283. CR 509.1b–c. See docs/rules-notes/d283-blocker-limits.md.
use card_model::BlockerLimit;
use engine_core::declaration::Refusal;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WARDEN: &str = "Test Canyon Warden";
const FOX: &str = "Test Canyon Fox";
const PLAIN: &str = "Name:Test Canyon Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const MUST: &str = "Name:Test Canyon Cub\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nS:Mode$ MustBlock | ValidCreature$ Card.Self\nOracle:This creature blocks each combat if able.";
const MIN: &str = "S:Mode$ MinMaxBlocker | ValidCard$ Creature.Self | Min$ 3";
const MAX: &str = "S:Mode$ MinMaxBlocker | ValidCard$ Card.Self | Max$ 1";
const ALL: &str = "S:Mode$ MinMaxBlocker | ValidCard$ Card.Self | Min$ All";
fn warden(body: &str) -> String {
    format!("Name:{WARDEN}\nManaCost:5\nTypes:Creature Giant\nPT:3/7\n{body}\nOracle:Text.")
}
fn setup(body: &str, other: &[&str]) -> Scenario {
    let giant = warden(body);
    let mut cards = vec![&giant[..], PLAIN, MUST];
    cards.extend_from_slice(other);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        283,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, a: ObjectId) {
    s.pass_all()
        .pick("attack B", |_, o| {
            *o == OptionDesc::Attack {
                attacker: a,
                defender: B,
            }
        })
        .pass_all();
}
fn block(s: &mut Script, id: ObjectId) {
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id),
    );
}
fn must(s: &Script) -> bool {
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    matches!(s.decision().prim, Primitive::PickN { min: 1, .. })
}
fn plan(s: &Script) -> engine_core::declaration::Rules {
    player_view(&s.st, B).declaration_rules.unwrap().rules
}

#[test]
fn the_first_block_commits_the_rest_to_reaching_the_minimum() {
    for n in [3, 6] {
        let mut sc = setup(&MIN.replace("Min$ 3", &format!("Min$ {n}")), &[]);
        let a = sc.card(A, Zone::Battlefield, WARDEN);
        let blockers = sc.cards(B, Zone::Battlefield, &vec![FOX; n]);
        let mut s = Script::new(sc.build());
        attack(&mut s, a);
        let r = plan(&s);
        assert_eq!(r.attackers[0].min_blockers, n as u32);
        assert_eq!(r.judge(&vec![None; n]), Ok(()));
        let mut few = vec![Some(0); n];
        few[0] = None;
        assert_eq!(
            r.judge(&few),
            Err(Refusal::BlockerCount {
                attacker: a,
                actual: n as u32 - 1,
                min: n as u32,
                max: None
            })
        );
        assert_eq!(r.judge(&vec![Some(0); n]), Ok(()));
        assert!(!must(&s));
        block(&mut s, blockers[0]);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        for &b in &blockers[1..] {
            assert!(must(&s));
            block(&mut s, b);
        }
        assert_eq!(
            s.st.combat.as_ref().unwrap().attackers[0].blockers,
            blockers
        );
    }
}

#[test]
fn a_maximum_applies_even_when_every_blocker_is_required() {
    for lure in [false, true] {
        let text = if lure {
            format!("{MAX}\nK:All creatures able to block CARDNAME do so.")
        } else {
            MAX.into()
        };
        let mut sc = setup(&text, &[]);
        let a = sc.card(A, Zone::Battlefield, WARDEN);
        let b = sc.cards(B, Zone::Battlefield, &[FOX; 3]);
        let mut s = Script::new(sc.build());
        attack(&mut s, a);
        let r = plan(&s);
        assert_eq!(r.attackers[0].max_blockers, Some(1));
        assert_eq!(r.best(&[]), Some(u32::from(lure)));
        assert!(matches!(
            r.judge(&[Some(0), Some(0), None]),
            Err(Refusal::BlockerCount {
                actual: 2,
                max: Some(1),
                ..
            })
        ));
        assert!(!must(&s));
        s.respond(Response::Pick(vec![]));
        block(&mut s, b[1]);
        assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].blockers, [b[1]]);
    }
}

#[test]
fn menace_and_different_bounds_are_intersected_before_maximizing_duties() {
    for body in [
        format!("K:Menace\n{MAX}"),
        format!("{MIN}\n{MAX}"),
        format!("{MAX}\n{MIN}"),
    ] {
        let mut sc = setup(&body, &[]);
        let id = sc.card(A, Zone::Battlefield, WARDEN);
        sc.cards(B, Zone::Battlefield, &["Test Canyon Cub"; 4]);
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        assert!(!s.st.combat.as_ref().unwrap().attackers[0].blocked);
    }
    let mut sc = setup(&format!("{MIN}\nK:Menace"), &[]);
    let id = sc.card(A, Zone::Battlefield, WARDEN);
    let sentry = sc.card(B, Zone::Battlefield, "Test Canyon Cub");
    let others = sc.cards(B, Zone::Battlefield, &[FOX; 2]);
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    assert!(must(&s));
    block(&mut s, sentry);
    assert!(must(&s));
    block(&mut s, others[0]);
    assert!(must(&s));
    block(&mut s, others[1]);
}

#[test]
fn all_includes_ineligible_creatures_but_only_the_defending_players() {
    for tapped in [true, false] {
        let mut sc = setup(ALL, &[]);
        let a = sc.card(A, Zone::Battlefield, WARDEN);
        let b = sc.cards(B, Zone::Battlefield, &[FOX; 3]);
        sc.card(C, Zone::Battlefield, FOX);
        if tapped {
            sc.tapped(b[0]);
        }
        let mut s = Script::new(sc.build());
        attack(&mut s, a);
        if tapped {
            assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        } else {
            assert_eq!(plan(&s).attackers[0].min_blockers, 3);
            block(&mut s, b[0]);
            assert!(must(&s));
        }
    }
}

#[test]
fn check_power_and_the_aura_after_attackers_are_declared() {
    let ward = "Name:Test Canyon Ward\nManaCost:2\nTypes:Enchantment\nS:Mode$ MinMaxBlocker | ValidCard$ Creature.YouCtrl+powerGE4 | Max$ 1\nOracle:Creatures you control with power 4 or greater can't be blocked by more than one creature.";
    let boost = "Name:Test Canyon Surge\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Target creature gets +1/+0 until end of turn.";
    let aura = "Name:Test Canyon Veil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ MinMaxBlocker | ValidCard$ Creature.EnchantedBy | Max$ 1 | Secondary$ True\nOracle:Enchant creature. Enchanted creature can't be blocked by more than one creature.";
    for (enchanted, pump) in [(true, false), (false, true), (false, false)] {
        let aura = aura.replace(
            "K:Enchant:Creature",
            "K:Enchant:Creature.YouCtrl:creature you control",
        );
        let mut sc = setup("K:Reach", &[ward, &aura, boost]);
        let id = sc.card(A, Zone::Battlefield, WARDEN);
        let veil = sc.card(
            if enchanted { A } else { B },
            Zone::Battlefield,
            "Test Canyon Veil",
        );
        let b = sc.cards(B, Zone::Battlefield, &[FOX; 2]);
        sc.attach(veil, if enchanted { id } else { b[0] });
        sc.card(A, Zone::Hand, "Test Canyon Surge");
        sc.card(A, Zone::Battlefield, "Test Canyon Ward");
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        if pump {
            s.cast("Test Canyon Surge")
                .target_object(id)
                .pay()
                .pass_all();
        }
        s.pass_all();
        let view = player_view(&s.st, B);
        let limits = &view
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .blocker_limits;
        assert_eq!(limits.contains(&BlockerLimit::AtMost(1)), enchanted || pump);
        block(&mut s, b[0]);
        assert_eq!(s.kind() == ChoiceKind::DeclareBlockers, !enchanted && !pump);
    }
}

#[test]
fn unsupported_forms_are_blocked() {
    for body in [
        MIN.replace("Min$ 3", "Min$ X"),
        MIN.replace("Min$ 3", "Min$ 0"),
        MAX.replace("Max$ 1", "Max$ 4294967296"),
        format!("{MIN} | Max$ 4"),
        format!("{MAX} | Secondary$ Unknown"),
        format!("{MAX} | CheckSVar$ Unknown"),
        MAX.replace("Card.Self", "Card.IsRemembered"),
    ] {
        assert!(!forge_test_blockers(&warden(&body)).is_empty(), "{body}");
    }
}
