//! D-258. A single source deals damage to two recipients simultaneously.
//! Invented cards. Rules in docs/rules-notes/d258-damage-map.md.

use engine_core::{
    Event, GameConfig, PlayerId, events::DamageTarget, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DUO: &str = "Name:Test Burst\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 4 | DamageMap$ True | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ DealDamage | Defined$ TargetedController | NumDmg$ 2 | SubAbility$ End\n\
    SVar:End:DB$ DamageResolve | SubAbility$ Draw\n\
    SVar:Draw:DB$ Draw | NumCards$ 1\nOracle:Text.";
const BODY: &str = "Name:Test Shell Fern\nManaCost:1\nTypes:Creature Plant\nPT:0/3\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rescue\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[spell, BODY, BOUNCE], &[]),
        258,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Zone::Hand, "Test Burst");
    sc
}

#[test]
fn damage_to_a_creature_and_its_controller_precedes_the_draw_and_death() {
    for exile in [true, false] {
        let spell = if exile {
            DUO.replace(
                "DamageMap$ True",
                "DamageMap$ True | ReplaceDyingDefined$ Targeted",
            )
        } else {
            DUO.into()
        };
        let mut sc = setup(&spell);
        let id = sc.card(B, Zone::Battlefield, "Test Shell Fern");
        let mut s = Script::new(sc.build());
        s.cast("Test Burst").target_object(id).pass_all();
        let log: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::DamageDealt { target, amount, .. } => Some((Some(*target), *amount)),
                Event::Drew { .. } => Some((None, 0)),
                _ => None,
            })
            .collect();
        assert_eq!(log.len(), 3);
        assert!(log[..2].contains(&(Some(DamageTarget::Object(id)), 4)));
        assert!(log[..2].contains(&(Some(DamageTarget::Player(B)), 2)));
        assert_eq!(log[2], (None, 0));
        assert_eq!(s.st.player(B).life, 18);
        let zone = if exile { Zone::Exile } else { Zone::Graveyard };
        assert!(s.find(B, zone, "Test Shell Fern").is_some());
    }
}

#[test]
fn one_source_hitting_the_same_player_once_can_deal_the_entire_sum() {
    let spell = DUO
        .replace("ValidTgts$ Creature", "ValidTgts$ Any")
        .replace("Defined$ TargetedController", "Defined$ You");
    let mut s = Script::new(setup(&spell).build());
    s.cast("Test Burst").target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 14);
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
    assert_eq!(
        s.count(
            |e| matches!(e,Event::DamageDealt{target:DamageTarget::Player(p),amount:6,..} if *p==A)
        ),
        1
    );
}

#[test]
fn two_distinct_target_words_can_choose_the_same_permanent() {
    let spell = DUO.replace("Defined$ TargetedController", "ValidTgts$ Creature");
    let mut sc = setup(&spell);
    let id = sc.card(B, Zone::Battlefield, "Test Shell Fern");
    let mut s = Script::new(sc.build());
    s.cast("Test Burst")
        .target_object(id)
        .target_object(id)
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
    assert_eq!(
        s.count(
            |e| matches!(e,Event::DamageDealt{target:DamageTarget::Object(o),amount:6,..} if *o==id)
        ),
        1
    );
}

#[test]
fn legality_is_checked_before_the_batch_and_only_once_per_target() {
    for second in [true, false] {
        let spell = DUO.replace(
            "Defined$ TargetedController",
            if second {
                "ValidTgts$ Player"
            } else {
                "Defined$ You"
            },
        );
        let mut sc = setup(&spell);
        let id = sc.card(B, Zone::Battlefield, "Test Shell Fern");
        sc.card(A, Zone::Hand, "Test Rescue");
        let mut s = Script::new(sc.build());
        s.cast("Test Burst").target_object(id);
        if second {
            s.target_player(B);
        }
        s.cast("Test Rescue")
            .target_object(id)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(B).life, if second { 18 } else { 20 });
        assert_eq!(s.st.player(A).life, 20);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(second));
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!second)
        );
    }
}

#[test]
fn no_unmatched_marker_or_intervening_effect_is_ignored() {
    for bad in [
        DUO.replace("DamageMap$ True | ", ""),
        DUO.replace("DamageMap$ True", "DamageMap$ False"),
        DUO.replace(" | SubAbility$ End", ""),
        DUO.replace("DamageResolve |", "DamageResolve | Condition$ Threshold |"),
        DUO.replace(
            "Defined$ TargetedController",
            "Defined$ TargetedController | DamageMap$ True",
        ),
        DUO.replace(
            "DB$ DealDamage | Defined$ TargetedController | NumDmg$ 2",
            "DB$ Draw | NumCards$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
