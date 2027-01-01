//! D-861. See docs/rules-notes/d861-discarded-spell.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOUT: &str = "Name:Test Vault Scout\nManaCost:2 G\nTypes:Creature Elf\nPT:1/3\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | CombatDamage$ True | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Find\n\
 SVar:Find:DB$ Draw | SubAbility$ Lose\n\
 SVar:Lose:DB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Use\n\
 SVar:Use:DB$ Play | Defined$ Remembered | Valid$ Card.IsRemembered | ValidZone$ Graveyard | ValidSA$ Spell | Optional$ True | WithoutManaCost$ True | ConditionPresent$ Card.Self+counters_GE2_CHARGE | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const TAX: &str = "Name:Test Ink Debt\nManaCost:5 B\nTypes:Sorcery\n\
 A:SP$ Draw | Cost$ 5 B PayLife<3> | NumCards$ 3 | SpellDescription$ Text.\nOracle:As an additional cost to cast this spell, pay 3 life.\\nDraw three cards.";
const DOG: &str = "Name:Test Escaping Wolf\nManaCost:4 G\nTypes:Creature Wolf\nPT:2/4\nK:Madness:3 G\nOracle:Text.";
const HILL: &str = "Name:Test Changing Hill\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Hill Sprite\nManaCost:3 R\nTypes:Creature Spirit\nPT:2/1\nOracle:";
const KILL: &str = "Name:Test Hunt Elf\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn hit(marks: u32, remove: bool, discarded: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCOUT, TAX, DOG, HILL, KILL], &[]),
        861,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    let id = sc.card(A, Battlefield, "Test Vault Scout");
    if marks > 0 {
        sc.counters(id, CounterKind::CHARGE, marks);
    }
    sc.card(A, Hand, discarded);
    sc.card(A, Graveyard, "Test Ink Debt");
    sc.card(B, Hand, "Test Hunt Elf");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("charge counters")
            && text.contains("may cast the discarded card without paying its mana cost"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    if remove {
        s.pass().cast("Test Hunt Elf").target_object(id).pass_all();
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert!(s.find(A, Hand, "Island").is_some());
    s.pick(
        "discard",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==discarded),
    );
    (s, id)
}

// CR 608.2c,h (2026-11-06).
#[test]
fn use_the_updated_count_or_the_last_known_count_after_departure() {
    for (n, remove, ready) in [
        (0, false, false),
        (1, false, true),
        (1, true, false),
        (2, true, true),
    ] {
        let (mut s, id) = hit(n, remove, "Test Ink Debt");
        if !remove {
            assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), n + 1);
        }
        assert_eq!(
            matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
            ready
        );
        if ready {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.zones.list(Graveyard, A).len(),
            if remove { 3 } else { 2 }
        );
    }
}

// CR 118.8, 118.9, 608.2g (2026-11-06).
#[test]
fn offer_only_the_new_identity_and_keep_the_additional_cost() {
    let (mut s, _) = hit(1, false, "Test Ink Debt");
    let new = *s.st.zones.list(Graveyard, A).last().unwrap();
    assert_eq!(s.options(), &[OptionDesc::Card { card: new }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0])).pay();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.player(A).life, 37);
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 1);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, A).len(), 4);
    }
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 400.7j, 702.35a (2026-11-06).
#[test]
fn a_madness_discard_still_offers_the_new_card_in_exile() {
    let (mut s, _) = hit(1, false, "Test Escaping Wolf");
    let new = s.find(A, Exile, "Test Escaping Wolf").unwrap();
    assert_eq!(s.options(), &[OptionDesc::Card { card: new }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, "Test Escaping Wolf").is_none());
    // Madness triggers after the whole resolution and has no card left.
    s.pass_all().pass_all();
    assert!(s.find(A, Battlefield, "Test Escaping Wolf").is_some());
}

// CR 601.3e, 712.8 (2026-11-06).
#[test]
fn a_spell_on_the_back_qualifies_but_a_land_does_not() {
    let (s, _) = hit(1, false, "Forest");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let (mut s, _) = hit(1, false, "Test Changing Hill");
    assert!(matches!(
        s.options(),
        [OptionDesc::CastFace { face: 1, .. }]
    ));
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Battlefield, "Test Hill Sprite").is_some());
}

#[test]
fn reject_different_zones_costs_or_memory() {
    for bad in [
        SCOUT.replace("ValidZone$ Graveyard", "ValidZone$ Hand"),
        SCOUT.replace("NumCards$ 1", "NumCards$ 2"),
        SCOUT.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        SCOUT.replace("Optional$ True", "Optional$ False"),
        SCOUT.replace("Valid$ Card.IsRemembered", "Valid$ Card"),
        SCOUT.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Find",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
