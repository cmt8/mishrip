//! D-1335. CR 113.10, 603.2c, 603.6c and 613.1f.
use card_model::{AbilityDef, Color, CounterKind, CounterName, Keyword, Quality, Trigger};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Brass Watcher\nManaCost:2\nTypes:Creature Scout\nPT:1/3\n\
 T:Mode$ BecomesTarget | ValidTarget$ Creature.OppCtrl+inZoneBattlefield | ValidSource$ SpellAbility.YouCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | Defined$ TriggeredTargetLKICopy | CounterType$ BOUNTY | CounterNum$ 1\n\
 A:AB$ AnimateAll | Cost$ 1 | ValidCards$ Permanent.OppCtrl | RemoveKeywords$ Hexproof & Indestructible & Protection & Shroud & Ward | SpellDescription$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.counters_GE1_BOUNTY | TriggerZones$ Battlefield | Execute$ Bonus | TriggerDescription$ Text.\n\
 SVar:Bonus:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2\nOracle:Whenever a creature an opponent controls becomes the target of a spell or ability you control, put a bounty counter on it.";
const BRIGHT: &str = "Name:Test Glitter Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/2\nK:Ward:1\nK:Ward:3\nK:Shroud\nK:Protection from red\nK:Protection from blue\nK:Hexproof\nK:Indestructible\nK:Vigilance\nOracle:Text.";
const PLAIN: &str = "Name:Test Cave Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const STRIKE: &str = "Name:Test Crackle\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ROD: &str = "Name:Test Thorns\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, BRIGHT, PLAIN, STRIKE, ROD], &[]),
        1335,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Crackle");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn bounty() -> CounterKind {
    CounterKind::Named(CounterName::new("bounty").unwrap())
}
fn guarded(s: &Script, id: ObjectId, yes: bool) {
    let c = chars(&s.st, id);
    assert!(c.has(Keyword::Vigilance));
    assert_eq!(
        c.abilities
            .iter()
            .filter(|a| matches!(
                s.st.catalog.ability(**a),
                AbilityDef::Triggered {
                    when: Trigger::Ward,
                    ..
                }
            ))
            .count(),
        if yes { 2 } else { 0 }
    );
    for k in [
        Keyword::Shroud,
        Keyword::Hexproof,
        Keyword::Indestructible,
        Keyword::Protection(Quality::Color(Color::Red)),
        Keyword::Protection(Quality::Color(Color::Blue)),
    ] {
        assert_eq!(c.has(k), yes, "{k:?}");
    }
}
#[test]
fn remove_every_quality_and_ward_cost_from_only_opponents_then_mark_and_destroy() {
    let mut sc = scene();
    let watch = sc.card(A, Battlefield, "Test Brass Watcher");
    let own = sc.card(A, Battlefield, "Test Glitter Bear");
    let other = sc.card(B, Battlefield, "Test Glitter Bear");
    let mut s = Script::new(sc.build());
    guarded(&s, other, true);
    s.activate("Test Brass Watcher").pay().pass_all();
    guarded(&s, other, false);
    guarded(&s, own, true);
    s.cast("Test Crackle").target_object(other).pay().pass_all();
    assert_eq!(s.st.object(other).counters_of(bounty()), 1);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all().pass_all();
    assert!(s.find(B, Graveyard, "Test Glitter Bear").is_some());
    assert_eq!(s.st.object(watch).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn an_ability_you_control_marks_an_opposing_creature_only() {
    for (player, victim, marked) in [(A, A, false), (A, B, true), (B, A, false), (B, B, false)] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Brass Watcher");
        sc.card(player, Battlefield, "Test Thorns");
        let bear = sc.card(victim, Battlefield, "Test Cave Bear");
        let mut s = Script::new(sc.build());
        if player == B {
            s.pass();
        }
        s.activate("Test Thorns")
            .target_object(bear)
            .pay()
            .pass_all();
        assert_eq!(s.st.object(bear).counters_of(bounty()), u32::from(marked));
    }
}

#[test]
fn the_death_trigger_counts_your_own_marked_creature_but_not_an_unmarked_one() {
    for n in [0, 1, 3] {
        let mut sc = scene();
        let watch = sc.card(A, Battlefield, "Test Brass Watcher");
        let bear = sc.card(A, Battlefield, "Test Cave Bear");
        if n > 0 {
            sc.counters(bear, bounty(), n);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Crackle").target_object(bear).pay().pass_all();
        if n > 0 {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(watch).counters_of(CounterKind::PlusOne),
            if n > 0 { 2 } else { 0 }
        );
    }
}

#[test]
fn unknown_qualifiers_and_extra_prohibitions_are_not_accepted() {
    for (key, other) in [
        (" & Ward", " & Ward:2"),
        ("SpellAbility.YouCtrl", "SpellAbility.Other"),
        (" & Ward", " & Ward | CantHaveKeyword$ Ward"),
        ("TriggeredTargetLKICopy", "TriggeredPlayerLKICopy"),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(key, other)).is_empty(),
            "{other}"
        );
    }
}
