//! D-637. CR 400.7, 608.2c, 611.2, 615.1, 701.15. Invented cards.
use card_model::{CounterKind::PlusOne, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const UNIT: &str =
    "Name:Test Sleepy Lobster\nManaCost:0\nTypes:Creature Crab\nPT:2/4\nOracle:Text.";
const LATE: &str =
    "Name:Test Late Lobster\nManaCost:0\nTypes:Creature Crab\nPT:2/4\nK:Flash\nOracle:Flash";
const SCOLD: &str = "Name:Test Loud Bell\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Goad | Defined$ Valid Creature.OppCtrl | SubAbility$ Later | SpellDescription$ Text.\n\
SVar:Later:DB$ Effect | RememberObjects$ Valid Creature.OppCtrl | StaticAbilities$ Limit | Duration$ UntilYourNextTurn\n\
SVar:Limit:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Card.IsRemembered | AddHiddenKeyword$ CARDNAME can't block. | Description$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Hard Shell\nManaCost:0\nTypes:Instant\n\
A:SP$ PumpAll | ValidCards$ Permanent.YouCtrl+HasCounters | KW$ Hexproof & Indestructible | SubAbility$ Later | SpellDescription$ Text.\n\
SVar:Later:DB$ Effect | ReplacementEffects$ Protect | RememberObjects$ Valid Permanent.YouCtrl+HasCounters | SubAbility$ More | SpellDescription$ Text.\n\
SVar:Protect:Event$ DamageDone | Prevent$ True | ValidTarget$ Card.IsRemembered | Description$ Text.\n\
SVar:More:DB$ Proliferate | SpellDescription$ Text.\nOracle:Text.";
const HEAT: &str = "Name:Test Boiling Pot\nManaCost:0\nTypes:Instant\n\
A:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SWAP: &str = "Name:Test Change Shell\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        637,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn goad_and_blocking_use_the_same_opponents_creatures_and_skip_later_arrivals() {
    let mut sc = setup(&[UNIT, LATE, SCOLD]);
    let own = sc.card(A, Battlefield, "Test Sleepy Lobster");
    let first = sc.card(B, Battlefield, "Test Sleepy Lobster");
    let second = sc.card(C, Battlefield, "Test Sleepy Lobster");
    sc.card(B, Hand, "Test Late Lobster");
    let spell = sc.card(A, Hand, "Test Loud Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        text.contains("until your next turn, those creatures can't block"),
        "{text}"
    );
    s.cast("Test Loud Bell").pass_all();
    s.pass().cast("Test Late Lobster").pass_all();
    let late = s.find(B, Battlefield, "Test Late Lobster").unwrap();
    let battlefield = player_view(&s.st, C).battlefield;
    for id in [own, first, second, late] {
        let expected = if [first, second].contains(&id) {
            vec![A]
        } else {
            vec![]
        };
        assert_eq!(
            battlefield.iter().find(|o| o.id == id).unwrap().goaded,
            expected
        );
    }
    s.pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: own,
            defender: B,
        }
    })
    .pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    assert!(s.options().contains(&OptionDesc::Block {
        attacker: own,
        blocker: late
    }));
    assert!(!s.options().contains(&OptionDesc::Block {
        attacker: own,
        blocker: first
    }));
}

#[test]
fn prevention_tracks_original_objects_through_proliferation_and_later_counters() {
    let clear = SWAP
        .replace("Test Change Shell", "Test Clear Shell")
        .replace("PutCounter", "RemoveCounter");
    let mut sc = setup(&[UNIT, SHIELD, HEAT, SWAP, &clear]);
    let marked = sc.card(A, Battlefield, "Test Sleepy Lobster");
    let second = sc.card(A, Battlefield, "Test Sleepy Lobster");
    let later = sc.card(A, Battlefield, "Test Sleepy Lobster");
    let enemy = sc.card(B, Battlefield, "Test Sleepy Lobster");
    for id in [marked, second, enemy] {
        sc.counters(id, PlusOne, 1);
    }
    sc.cards(
        A,
        Hand,
        &["Test Boiling Pot", "Test Change Shell", "Test Clear Shell"],
    );
    let spell = sc.card(A, Hand, "Test Hard Shell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(text.contains("those permanents this turn"), "{text}");
    s.cast("Test Hard Shell").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pick("more", |_, o| *o == OptionDesc::Card { card: marked });
        assert_eq!(g.st.object(marked).counters_of(PlusOne), 2);
        g.cast("Test Clear Shell").target_object(second).pass_all();
        assert_eq!(g.st.object(second).counters_of(PlusOne), 0);
        g.cast("Test Change Shell").target_object(later).pass_all();
        g.cast("Test Boiling Pot").pass_all();
        for id in [marked, second, later, enemy] {
            let covered = [marked, second].contains(&id);
            let ch = chars(&g.st, id);
            assert_eq!(ch.has(Keyword::Hexproof), covered);
            assert_eq!(ch.has(Keyword::Indestructible), covered);
            assert_eq!(g.st.object(id).damage_marked, u32::from(!covered));
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn unrelated_rules_and_mismatched_filters_fail_closed() {
    for card in [
        SCOLD.replace(
            "RememberObjects$ Valid Creature.OppCtrl",
            "RememberObjects$ Valid Creature",
        ),
        SCOLD.replace("UntilYourNextTurn", "UntilTheEndOfYourNextTurn"),
        SCOLD.replace("can't block.", "can't attack."),
        SHIELD.replace(
            "RememberObjects$ Valid Permanent.YouCtrl+HasCounters",
            "RememberObjects$ Valid Permanent",
        ),
        SHIELD.replace("Prevent$ True", "Prevent$ False"),
        SHIELD.replace("Prevent$ True", "Prevent$ True | IsCombat$ True"),
        SHIELD.replace("DB$ Proliferate", "DB$ Proliferate | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
