//! D-265. See docs/rules-notes/d265-prevent-amount.md.
use engine_core::events::DamageTarget;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SENTRY: &str = "Name:Test Cinder Sentry\nManaCost:R\nTypes:Creature Human\nPT:4/5\n\
    A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Glaze Stone\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const BARRIER: &str = "Name:Test Cooling Shell\nManaCost:0\nTypes:Artifact\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | PreventionEffect$ True | ReplaceWith$ Cool | Description$ Text.\n\
    SVar:Cool:DB$ ReplaceDamage | Amount$ 2\nOracle:Text.";

fn scene(barrier: &str, other: &[&str]) -> Scenario {
    let mut cards = vec![barrier, STONE, SENTRY];
    cards.extend_from_slice(other);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        265,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(B, Battlefield, "Test Cooling Shell");
    sc.cards(A, Hand, &["Test Glaze Stone", "Test Glaze Stone"]);
    sc
}

fn hit(s: &mut Script) {
    s.cast("Test Glaze Stone").target_player(B).pay().pass_all();
}
fn prevented(s: &Script) -> Vec<u32> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::DamagePrevented {
                target: DamageTarget::Player(B),
                amount,
            } => Some(*amount),
            _ => None,
        })
        .collect()
}

#[test]
fn recalculate_each_prevention_instead_of_spending_a_shield() {
    for (formula, expected) in [
        ("2", 2),
        ("9", 5),
        ("ReplaceCount$DamageAmount/HalfUp", 3),
        ("ReplaceCount$DamageAmount/Minus.1", 4),
        ("Count$Valid Creature.YouCtrl", 1),
    ] {
        let barrier = BARRIER.replace("Amount$ 2", &format!("Amount$ Limit\nSVar:Limit:{formula}"));
        let mut sc = scene(&barrier, &[]);
        sc.card(B, Battlefield, "Test Cinder Sentry");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        hit(&mut s);
        assert_eq!(s.st.player(B).life, 40 - 2 * (5 - expected), "{formula}");
        assert_eq!(prevented(&s), [expected as u32; 2]);
        assert!(s.st.shields.is_empty());
    }
}

#[test]
fn source_types_check_the_event_object_even_when_sacrificed() {
    for (source, expected_spell, expected_ability) in [
        ("Spell", 3, 5),
        ("Creature.inZoneBattlefield", 5, 3),
        ("Artifact.inZoneBattlefield", 5, 5),
        ("Card.RedSource", 5, 3),
        ("Card.BlueSource", 5, 5),
        ("Card.RedSource+YouCtrl", 5, 5),
        ("Card.RedSource+OppCtrl", 5, 3),
        ("Card.BlueSource,Card.RedSource", 5, 3),
        ("Card.RedSource+OppCtrl,Instant.OppCtrl", 3, 3),
        ("Card.RedSource+OppCtrl,Creature.OppCtrl", 5, 3),
        ("Card.OppCtrl,Emblem.OppCtrl", 3, 3),
    ] {
        let barrier = BARRIER.replace(
            "ValidTarget$ You",
            &format!("ValidSource$ {source} | ValidTarget$ You"),
        );
        let mut sc = scene(&barrier, &[]);
        sc.card(A, Battlefield, "Test Cinder Sentry");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(s.st.player(B).life, 40 - expected_spell, "{source}");
        s.activate("Test Cinder Sentry")
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!(
            s.st.player(B).life,
            40 - expected_spell - expected_ability,
            "{source}"
        );
    }
}

#[test]
fn chosen_order_changes_rounding_and_replays() {
    let half = BARRIER
        .replace("Test Cooling Shell", "Test Thin Ice")
        .replace(
            "Amount$ 2",
            "Amount$ Limit\nSVar:Limit:ReplaceCount$DamageAmount/HalfUp",
        );
    for (first, damage) in [("Test Cooling Shell", 1), ("Test Thin Ice", 0)] {
        let mut sc = scene(BARRIER, &[&half]);
        sc.card(B, Battlefield, "Test Thin Ice");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), B);
        let saved = load_json(&save_json(&s.st)).unwrap();
        let mut restored = Script::new(saved);
        for play in [&mut s, &mut restored] {
            play.pick(
                "first",
                |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)==first),
            );
            assert_eq!(play.st.player(B).life, 40 - damage);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn combat_prevents_separately_per_source_while_the_artifact_is_untapped() {
    let barrier = BARRIER.replace(
        "ValidTarget$ You",
        "IsPresent$ Card.Self+untapped | IsCombat$ True | ValidTarget$ You",
    );
    for tapped in [true, false] {
        let mut sc = scene(&barrier, &[]);
        sc.cards(
            A,
            Battlefield,
            &["Test Cinder Sentry", "Test Cinder Sentry"],
        );
        let mut s = Script::new(sc.build());
        let id = s.find(B, Battlefield, "Test Cooling Shell").unwrap();
        if tapped {
            engine_core::actions::execute(
                &mut s.st,
                engine_core::actions::GameAction::Tap {
                    object: id,
                    cause: engine_core::events::TapCause::Effect,
                },
            );
        }
        hit(&mut s);
        for _ in 0..80 {
            if s.st.turn.step == Step::EndOfCombat {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                    matches!(o, OptionDesc::Attack { defender: B, .. })
                }),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
                kind => panic!("{kind:?}"),
            };
        }
        assert_eq!(s.st.player(B).life, if tapped { 27 } else { 31 });
        assert_eq!(prevented(&s), if tapped { vec![] } else { vec![2, 2] });
    }
}

#[test]
fn unsupported_modifiers_do_not_fall_back_to_unconditional_prevention() {
    for b in [
        BARRIER
            .replace("ValidTarget$ You", "ValidSource$ Card.RedSource | ValidTarget$ You")
            .replace("Oracle:Text.", "Oracle:If a red source you control would deal damage to you, prevent 2 of that damage."),
        BARRIER.replace("Amount$ 2", "Amount$ Unsupported"),
        BARRIER.replace("Amount$ 2", "Amount$ 2 | SubAbility$ Again"),
        BARRIER.replace("ValidTarget$ You", "ValidTarget$ You | Optional$ True"),
        BARRIER.replace("ValidTarget$ You", "ValidTarget$ You | AlwaysReplace$ True"),
        BARRIER.replace(
            "ValidTarget$ You",
            "ValidTarget$ You | IsPresent$ Card.Self+tapped",
        ),
        BARRIER.replace(
            "ValidTarget$ You",
            "ValidTarget$ You | ValidSource$ Card.RedSource,Emblem.YouCtrl",
        ),
        BARRIER.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
    ] {
        assert!(!forge_test_blockers(&b).is_empty(), "{b}");
    }
}
