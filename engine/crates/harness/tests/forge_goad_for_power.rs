//! D-2550. One optional target per opponent and a single signed power total.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const SOURCE: &str = "Test Hilltop Herald";
const HERALD: &str = "Name:Test Hilltop Herald\nManaCost:0\nTypes:Creature Wolf\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Call | TriggerDescription$ Text.\n\
SVar:Call:DB$ Goad | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | RememberGoaded$ True | SubAbility$ Grow\n\
SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ Strength | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Seats:PlayerCountOpponents$Amount\nSVar:Strength:Remembered$CardPower\nOracle:Text.";
const CAT: &str = "Name:Test Hilltop Hill Cat\nManaCost:0\nTypes:Creature Cat\nPT:5/5\nOracle:";
const OX: &str = "Name:Test Hilltop Old Ox\nManaCost:0\nTypes:Creature Ox\nPT:-2/5\nOracle:";
const TAKE: &str = "Name:Test Hilltop Grab\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const KILL: &str = "Name:Test Hilltop Vanish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const DOUBLE: &str = "Name:Test Hilltop Chorus\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Double | Description$ Text.\n\
SVar:Double:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[HERALD, CAT, OX, TAKE, KILL, DOUBLE], &[]),
        2550,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &[SOURCE, "Test Hilltop Vanish"]);
    sc.card(B, Hand, "Test Hilltop Grab");
    sc
}
fn reward(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, SOURCE).unwrap())
        .counters_of(K::PlusOne)
}

#[test]
fn skipped_opponent_keeps_later_slot_and_one_signed_total_across_save() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Hilltop Chorus");
    let cat = sc.card(B, Battlefield, "Test Hilltop Hill Cat");
    let skip = sc.card(C, Battlefield, "Test Hilltop Hill Cat");
    let ox = sc.card(D, Battlefield, "Test Hilltop Old Ox");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, SOURCE).unwrap())).join(" ");
    assert!(
        words.contains("each opponent") && words.contains("total power"),
        "{words}"
    );
    s.cast(SOURCE)
        .pass_all()
        .target_object(cat)
        .respond(Response::Pick(vec![]));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut loaded] {
        s.target_object(ox).pass_all();
        assert_eq!(s.st.object(cat).goaded, [A]);
        assert!(s.st.object(skip).goaded.is_empty());
        assert_eq!(s.st.object(ox).goaded, [A]);
        assert_eq!(reward(s), 6);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn control_change_between_opponents_invalidates_original_slot() {
    let mut sc = scene();
    let cat = sc.card(C, Battlefield, "Test Hilltop Hill Cat");
    let other = sc.card(D, Battlefield, "Test Hilltop Hill Cat");
    let mut s = Script::new(sc.build());
    s.cast(SOURCE)
        .pass_all()
        .target_object(cat)
        .target_object(other)
        .pass()
        .cast("Test Hilltop Grab")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert!(s.st.object(cat).goaded.is_empty());
    assert_eq!(s.st.object(other).goaded, [A]);
    assert_eq!(reward(&s), 5);
}

#[test]
fn departing_source_does_not_stop_goad_and_a_missing_target_gives_nothing() {
    for source in [false, true] {
        let mut sc = scene();
        let cat = sc.card(D, Battlefield, "Test Hilltop Hill Cat");
        let mut s = Script::new(sc.build());
        s.cast(SOURCE).pass_all().target_object(cat);
        let gone = if source {
            s.find(A, Battlefield, SOURCE).unwrap()
        } else {
            cat
        };
        s.cast("Test Hilltop Vanish")
            .target_object(gone)
            .pass_all()
            .pass_all();
        if source {
            assert_eq!(s.st.object(cat).goaded, [A]);
            assert_eq!(
                s.st.object(s.find(A, Graveyard, SOURCE).unwrap())
                    .counters_of(K::PlusOne),
                0
            );
        } else {
            assert_eq!(reward(&s), 0);
        }
    }
}

#[test]
fn all_skipped_and_negative_total_place_no_counters() {
    for skip in [false, true] {
        let mut sc = scene();
        let ox = sc.card(C, Battlefield, "Test Hilltop Old Ox");
        let mut s = Script::new(sc.build());
        s.cast(SOURCE).pass_all();
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(ox);
        }
        s.pass_all();
        assert_eq!(s.st.object(ox).goaded.is_empty(), skip);
        assert_eq!(reward(&s), 0);
    }
}

#[test]
fn repeat_goad_counts_power_once_and_only_different_players_add_requirements() {
    for prior in [A, B] {
        let mut sc = scene();
        let cat = sc.card(D, Battlefield, "Test Hilltop Hill Cat");
        let mut st = sc.build();
        st.objects.get_mut(&cat).unwrap().goaded.push(prior);
        let mut s = Script::new(st);
        s.cast(SOURCE).pass_all().target_object(cat).pass_all();
        assert_eq!(reward(&s), 5);
        let goads = &s.st.object(cat).goaded;
        assert_eq!(goads.iter().filter(|&&p| p == A).count(), 1);
        assert_eq!(goads.contains(&B), prior == B);
    }
}

#[test]
fn changed_scope_math_or_cleanup_is_blocked() {
    assert!(forge_test_blockers(HERALD).is_empty());
    for (from, to) in [
        ("PlayerCountOpponents", "PlayerCountPlayers"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Creature.OppCtrl", "Creature"),
        ("Remembered$CardPower", "Remembered$CardToughness"),
        ("CounterType$ P1P1", "CounterType$ M1M1"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        (
            "CounterNum$ Strength",
            "CounterNum$ Strength | Defined$ Targeted",
        ),
    ] {
        assert!(
            !forge_test_blockers(&HERALD.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
