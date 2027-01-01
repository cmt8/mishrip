//! D-2821. CR 111.2, 122.1, 603.3d, 608.2b,h, 613.1b,d, 614.6, 701.7a and 701.10e.
//! See docs/rules-notes/d2821-tokens-for-target-counters.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Vine Sage";
const BOAR: &str = "Test Vine Boar";
const SEED: &str = "Name:Test Vine Seed\nManaCost:no cost\nTypes:Creature Plant\nPT:1/1\nOracle:";
const SAGE:&str="Name:Test Vine Sage
ManaCost:0
Types:Creature Elf
PT:2/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Sow | TriggerDescription$ Text.
SVar:Sow:DB$ Token | ValidTgts$ Player | TokenOwner$ You | TokenScript$ test_seed | TokenAmount$ Count$Valid Creature.ControlledBy TargetedPlayer$CardCounters.ALL
A:AB$ MultiplyCounter | ValidTgts$ Creature | Cost$ T | SpellDescription$ Text.
Oracle:Text.";
const MORE:&str="Name:Test Vine Growth
ManaCost:1
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ New
SVar:New:ReplaceCount$CounterNum/Plus.1
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ ReplaceToken | Type$ Amount
Oracle:Text.";
const SHIELD: &str = "Name:Test Vine Shield\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Vine Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn facts() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                SAGE,
                MORE,
                SHIELD,
                TAKE,
                "Name:Test Vine Boar\nManaCost:1\nTypes:Creature Boar\nPT:1/1\nOracle:",
            ],
            &[("test_seed", SEED)],
        ),
        2821,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Vine Borrow"]);
    sc.card(B, Hand, "Test Vine Shield");
    sc
}
fn created(s: &Script) -> usize {
    let mut n = 0;
    for &id in &s.st.zones.battlefield {
        let o = s.st.object(id);
        if o.is_token {
            assert_eq!((o.owner, o.controller), (A, A));
            n += 1;
        }
    }
    n
}
#[test]
fn count_each_counter_on_the_targets_current_creatures_but_create_for_the_trigger_controller() {
    for (seat, count) in [(A, 5), (B, 3)] {
        let mut sc = facts();
        let own = sc.card(A, Battlefield, BOAR);
        sc.counters(own, K::CHARGE, 1);
        let borrowed = sc.card(B, Battlefield, BOAR);
        sc.counters(borrowed, K::PlusOne, 4);
        let other = sc.card(B, Battlefield, BOAR);
        sc.counters(other, K::SHIELD, 2);
        sc.counters(other, K::STUN, 1);
        let ignored = sc.card(B, Battlefield, "Forest");
        sc.counters(ignored, K::CHARGE, 8);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("counters on creatures target player controls"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        assert_eq!(s.options().len(), 2);
        s.target_player(seat)
            .cast("Test Vine Borrow")
            .target_object(borrowed)
            .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(created(g), count);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn no_counters_and_an_illegal_target_create_nothing_for_different_reasons() {
    for protect in [true, false] {
        let mut sc = facts();
        let boar = sc.card(B, Battlefield, BOAR);
        if protect {
            sc.counters(boar, K::PlusOne, 3);
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_player(B);
        if protect {
            s.pass().cast("Test Vine Shield").pass_all();
        }
        s.pass_all();
        assert_eq!(created(&s), 0);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(protect)
        );
    }
}
#[test]
fn double_each_counter_kind_then_apply_the_token_replacement_to_the_whole_total() {
    let mut sc = facts();
    sc.cards(A, Battlefield, &[NAME, "Test Vine Growth"]);
    let boar = sc.card(A, Battlefield, BOAR);
    sc.counters(boar, K::PlusOne, 1);
    sc.counters(boar, K::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(boar).pass_all();
    assert_eq!(s.st.object(boar).counters_of(K::PlusOne), 3);
    assert_eq!(s.st.object(boar).counters_of(K::CHARGE), 4);
    s.cast(NAME).pass_all().target_player(A).pass_all();
    assert_eq!(created(&s), 14);
}
#[test]
fn reject_a_different_player_link_or_an_incomplete_counter_total() {
    let check = |text: &str| forge_test_blockers_with_tokens(text, &[("test_seed", SEED)]);
    assert_eq!(check(SAGE), Vec::<String>::new());
    for bad in [
        SAGE.replace("TokenOwner$ You", "TokenOwner$ TargetedPlayer"),
        SAGE.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        SAGE.replace("ControlledBy TargetedPlayer", "ControlledBy Opponent"),
        SAGE.replace("CardCounters.ALL", "CardCounters.CHARGE"),
        SAGE.replace("TokenOwner$ You", "TokenOwner$ You | TargetMax$ 2"),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}
