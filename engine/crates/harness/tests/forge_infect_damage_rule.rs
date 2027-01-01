//! D-2179. See docs/rules-notes/d2179-infect-damage-rule.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::LossReason,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BARRIER: &str = "Name:Test Last Line\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | ValidLoseReason$ LifeReachedZero | Layer$ CantHappen | Description$ Text.\n\
 S:Mode$ InfectDamage | ValidTarget$ You | CheckSVar$ Life | SVarCompare$ LE0 | Description$ Text.\nSVar:Life:Count$YourLifeTotal\nOracle:Text.";
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\nK:Lifelink\nOracle:Text.";
const LOSS: &str = "Name:Test Winter Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FIRE: &str = "Name:Test Flame\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Shatter Line\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[BARRIER, FOX, LOSS, FIRE, KILL], &[]),
        2179,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.life(A, 20);
    sc.life(B, life);
    sc.card(B, Battlefield, "Test Last Line");
    sc.cards(
        A,
        Hand,
        &[
            "Test Winter Toll",
            "Test Flame",
            "Test Flame",
            "Test Flame",
            "Test Shatter Line",
        ],
    );
    sc
}
fn status(s: &Script) -> (i32, u32) {
    let p = s.st.player(B);
    (p.life, p.counters_of(CounterKind::POISON))
}
#[test]
fn cr_120_4_use_the_life_total_before_all_simultaneous_hits() {
    for (life, expected) in [(1, (-3, 0)), (0, (0, 4)), (-1, (-1, 4))] {
        let mut sc = scene(life);
        let ids = [
            sc.card(A, Battlefield, "Test Snow Fox"),
            sc.card(A, Battlefield, "Test Snow Fox"),
        ];
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        for attacker in ids {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        while s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(status(&s), expected);
        assert_eq!(s.st.player(A).life, 24);
    }
}
#[test]
fn cr_119_3_direct_loss_remains_loss_and_protection_ends_with_its_source() {
    let mut s = Script::new(scene(1).build());
    let id = s.find(B, Battlefield, "Test Last Line").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("0 or less life") && text.contains("as though its source had infect"),
        "{text}"
    );
    s.cast("Test Flame").target_player(B).pass_all();
    assert_eq!(status(&s), (-3, 0));
    s.cast("Test Winter Toll").target_player(B).pass_all();
    assert_eq!(status(&s), (-5, 0));
    s.cast("Test Flame").target_player(B).pass_all();
    assert_eq!(status(&s), (-5, 4));
    s.cast("Test Shatter Line").target_object(id).pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::PlayerLost {
                player: B,
                reason: LossReason::ZeroLife
            }
        )),
        1
    );
}
#[test]
fn cr_704_5c_poison_remains_lethal() {
    let mut s = Script::new(scene(0).build());
    for _ in 0..3 {
        s.cast("Test Flame").target_player(B).pass_all();
    }
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::PlayerLost {
                player: B,
                reason: LossReason::Poison
            }
        )),
        1
    );
}
#[test]
fn other_conditions_and_recipients_remain_blocked() {
    for (a, b) in [
        ("LE0", "LE5"),
        ("YourLifeTotal", "CardsInHand"),
        ("ValidTarget$ You", "ValidTarget$ Opponent"),
        ("LE0", "LE0 | ValidSource$ Creature"),
    ] {
        assert!(!forge_test_blockers(&BARRIER.replace(a, b)).is_empty());
    }
}
