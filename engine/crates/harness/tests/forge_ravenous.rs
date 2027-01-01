//! D-856. CR 702.156 and 107.3m. Counters and the X threshold are independent.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Giant";
const GIANT: &str = "Name:Test River Giant\nManaCost:X 1\nTypes:Creature Giant\nPT:1/2\nK:Ravenous\nSVar:X:Count$xPaid\nOracle:Ravenous";
const RUNNER: &str = "Name:Test River Scout\nManaCost:X 1\nTypes:Creature Elf\nPT:1/2\nK:Ravenous\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Call | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Call:DB$ Token | TokenScript$ test_river_bird | TokenOwner$ You | TokenAmount$ N\n\
SVar:X:Count$xPaid\nSVar:N:Count$CardPower\nOracle:Ravenous";
const BIRD: &str =
    "Name:Test River Bird\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test River Spear\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test River Return\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test River Blessing\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const STOP: &str = "Name:Test River Dust\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
fn scene(giant: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[giant, RUNNER, KILL, RETURN, DOUBLE, STOP],
            &[("test_river_bird", BIRD)],
        ),
        856,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 11]);
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test River Spear",
            "Test River Return",
            "Test River Scout",
        ],
    );
    sc
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
#[test]
fn draw_depends_on_announced_x_even_if_mana_paid_or_counters_exceed_it() {
    let double_x = GIANT.replace("ManaCost:X 1", "ManaCost:X X 1");
    for (card, x, extra, n) in [
        (GIANT, 0, None, 0),
        (GIANT, 4, Some("Test River Blessing"), 8),
        (GIANT, 5, Some("Test River Dust"), 0),
        (GIANT, 6, None, 6),
        (double_x.as_str(), 3, None, 3),
        (double_x.as_str(), 5, None, 5),
    ] {
        let mut sc = scene(card);
        if let Some(name) = extra {
            sc.card(A, Battlefield, name);
        }
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(id));
        assert_eq!(text.len(), 1, "{text:?}");
        assert!(
            text[0].contains("Ravenous (") && text[0].contains("X is 5 or more"),
            "{text:?}"
        );
        s.cast(NAME).x(x).pay().pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
        assert_eq!(s.st.stack.len(), usize::from(x >= 5));
        assert_eq!(draws(&s), 0);
        if x >= 5 {
            s.pass_all();
            assert_eq!(draws(&s), 1);
        }
    }
}
#[test]
fn removal_preserves_the_pending_condition_but_reanimation_has_no_old_x() {
    let mut s = Script::new(scene(GIANT).build());
    s.cast(NAME).x(5).pay().pass_all();
    s.cast("Test River Spear").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        g.cast("Test River Return").target(NAME).pass_all();
        assert!(g.st.stack.is_empty());
        let id = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
    }
    assert_eq!(draws(&s), 1);
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_draw_survives_zero_toughness_when_counter_placement_is_forbidden() {
    let mut sc = scene(&GIANT.replace("PT:1/2", "PT:0/0"));
    sc.card(A, Battlefield, "Test River Dust");
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(5).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(draws(&s), 1);
}
#[test]
fn a_separate_attack_trigger_counts_current_power() {
    let mut sc = scene(GIANT);
    sc.turn(A, Step::BeginningOfCombat);
    let runner = sc.card(A, Battlefield, "Test River Scout");
    sc.counters(runner, CounterKind::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: runner,
            defender: B,
        }
    })
    .pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        4
    );
}
#[test]
fn only_plain_ravenous_on_a_creature_with_a_variable_mana_cost() {
    assert!(forge_test_blockers(GIANT).is_empty());
    for bad in [
        GIANT.replace("K:Ravenous", "K:Ravenous:2"),
        GIANT.replace("ManaCost:X 1", "ManaCost:1"),
        GIANT.replace("Creature Giant\nPT:1/2", "Artifact"),
        GIANT.replace("Count$xPaid", "Count$Valid Land.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
