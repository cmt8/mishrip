//! D-367. Invented scripts. See docs/rules-notes/d367-temporary-flashback.md.
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALL: &str = "Name:Test Echo Cycle\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ PumpAll | ValidCards$ Instant.YouCtrl,Sorcery.YouCtrl | KW$ Flashback | PumpZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Echo Wish\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn | TgtZone$ Graveyard | KW$ Flashback | PumpZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const MAGE: &str = "Name:Test Echo Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Wish | TriggerDescription$ Text.\n\
    SVar:Wish:DB$ Pump | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | TgtZone$ Graveyard | KW$ Flashback | PumpZone$ Graveyard\nOracle:Text.";
const SPARK: &str = "Name:Test Pale Spark\nManaCost:R\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const LATE: &str = "Name:Test Late Rain\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rat Recall\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Recall Ashes\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test No Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ALL, ONE, MAGE, spell, LATE, BOUNCE, RETURN, STOP], &[]),
        367,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Mountain");
    }
    sc
}

fn granted(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).abilities.iter().any(|a| a.granted)
}

#[test]
fn cr_611_2c_only_cards_currently_in_my_graveyard_gain_flashback() {
    let mut sc = setup(SPARK, 1);
    let spark = sc.card(A, Graveyard, "Test Pale Spark");
    let rain = sc.card(A, Graveyard, "Test Late Rain");
    let rat = sc.card(A, Graveyard, "Test Echo Rat");
    let theirs = sc.card(B, Graveyard, "Test Pale Spark");
    sc.cards(A, Hand, &["Test Echo Cycle", "Test Recall Ashes"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Pale Spark"));
    s.cast("Test Echo Cycle").pass_all();
    assert!(granted(&s, spark) && granted(&s, rain));
    assert!(!granted(&s, rat) && !granted(&s, theirs));
    assert!(!s.can_cast_with("Test Echo Cycle"));
    assert!(s.can_cast_with("Test Late Rain"));
    for p in [A, B] {
        let v = player_view(&s.st, p);
        assert_eq!(
            v.players[0]
                .graveyard
                .iter()
                .filter(|c| !c.granted.is_empty())
                .count(),
            2
        );
        assert!(v.players[1].graveyard.iter().all(|c| c.granted.is_empty()));
    }
    s.cast("Test Recall Ashes").target_object(rain).pass_all();
    s.cast("Test Late Rain").pass_all();
    assert!(!s.can_cast_with("Test Recall Ashes"));
    assert!(!s.can_cast_with("Test Late Rain"));
    let fresh = s.find(A, Graveyard, "Test Late Rain").unwrap();
    assert_ne!(fresh, rain);
    assert!(!granted(&s, fresh));
    s.cast_with("Test Pale Spark").pay();
    assert!(!granted(&s, s.st.stack[0].id));
    s.pass_all();
    assert!(s.find(A, Exile, "Test Pale Spark").is_some());
    assert_eq!(s.st.player(A).life, 26);
}

#[test]
fn cr_611_2a_grant_survives_its_source_and_ends_at_cleanup() {
    let mut sc = setup(SPARK, 1);
    let spark = sc.card(A, Graveyard, "Test Pale Spark");
    sc.cards(A, Hand, &["Test Echo Rat", "Test Rat Recall"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Rat")
        .pass_all()
        .target_object(spark)
        .pass_all();
    s.cast("Test Rat Recall").target("Test Echo Rat").pass_all();
    assert!(s.can_cast_with("Test Pale Spark"));
    let turn = s.st.turn.turn_number;
    for _ in 0..60 {
        if s.st.turn.turn_number != turn {
            break;
        }
        s.pass();
    }
    assert_ne!(s.st.turn.turn_number, turn);
    assert!(!granted(&s, spark));
}

#[test]
fn cr_608_2b_losing_the_graveyard_target_in_response() {
    let mut sc = setup(SPARK, 1);
    sc.card(B, Graveyard, "Test Pale Spark");
    sc.card(A, Graveyard, "Test Echo Rat");
    sc.card(A, Hand, "Test Echo Wish");
    assert!(!Script::new(sc.build()).can_cast("Test Echo Wish"));
    let mut sc = setup(SPARK, 1);
    sc.card(B, Graveyard, "Test Pale Spark");
    sc.card(A, Graveyard, "Test Echo Rat");
    sc.card(A, Hand, "Test Echo Wish");
    let spark = sc.card(A, Graveyard, "Test Pale Spark");
    sc.card(B, Hand, "Test Recall Ashes");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Wish");
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(spark)
        }]
    );
    s.target_object(spark)
        .pass()
        .cast("Test Recall Ashes")
        .target_object(spark)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Pale Spark").is_some());
    assert!(s.st.continuous.is_empty());
}

#[test]
fn cr_702_34a_countered_spell_still_goes_to_exile_and_replays() {
    let mut sc = setup(SPARK, 1);
    sc.card(A, Hand, "Test Echo Wish");
    sc.card(A, Graveyard, "Test Pale Spark");
    sc.card(A, Graveyard, "Test Late Rain");
    sc.card(B, Hand, "Test No Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Wish")
        .target("Test Pale Spark")
        .pass_all();
    assert!(!s.can_cast_with("Test Late Rain"));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast_with("Test Pale Spark").pay().pass();
        g.cast("Test No Echo").target("Test Pale Spark").pass_all();
        assert!(g.find(A, Exile, "Test Pale Spark").is_some());
        assert_eq!(g.st.player(A).life, 20);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_118_9d_require_mana_and_any_additional_costs() {
    let spell = SPARK.replace("LifeAmount$", "Cost$ R Discard<1/Card> | LifeAmount$");
    for (lands, spare) in [(0, true), (1, false), (1, true)] {
        let mut sc = setup(&spell, lands);
        sc.card(A, Hand, "Test Echo Cycle");
        sc.card(A, Graveyard, "Test Pale Spark");
        if spare {
            sc.card(A, Hand, "Test Late Rain");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Echo Cycle").pass_all();
        let ok = lands > 0 && spare;
        assert_eq!(s.can_cast_with("Test Pale Spark"), ok);
        if ok {
            s.cast_with("Test Pale Spark").pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Exile, "Test Pale Spark").is_some());
            assert!(s.find(A, Graveyard, "Test Late Rain").is_some());
            assert!(!s.can_cast_with("Test Late Rain"));
        }
    }
}

#[test]
fn cr_702_34a_uses_each_proposed_half_but_never_a_permanent() {
    for (layout, back, allowed) in [
        (
            "Split",
            "Name:Test Pale Flare\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.",
            true,
        ),
        (
            "Modal",
            "Name:Test Pale Flare\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:Text.",
            false,
        ),
    ] {
        let spell = SPARK.replace(
            "Oracle:Text.",
            &format!("AlternateMode:{layout}\nOracle:Text.\n\nALTERNATE\n\n{back}"),
        );
        let mut sc = setup(&spell, 0);
        sc.card(A, Hand, "Test Echo Cycle");
        sc.card(
            A,
            Graveyard,
            if allowed {
                "Test Pale Spark // Test Pale Flare"
            } else {
                "Test Pale Spark"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Echo Cycle").pass_all();
        assert!(!s.can_cast_with("Test Pale Spark"));
        assert_eq!(s.can_cast_with("Test Pale Flare"), allowed);
        if allowed {
            s.cast_with("Test Pale Flare").pass_all();
            assert_eq!(s.st.player(A).life, 22);
            assert_eq!(s.st.zones.exile.len(), 1);
        }
    }
}

#[test]
fn reject_unsupported_recipients_durations_and_costs() {
    for bad in [
        ALL.replace("Instant.YouCtrl,Sorcery.YouCtrl", "Card.YouCtrl"),
        ALL.replace("YouCtrl", "OppCtrl"),
        ALL.replace("KW$ Flashback", "KW$ Flashback:0"),
        ONE.replace("YouOwn", "OppOwn"),
        ONE.replace("TgtZone$ Graveyard", "TgtZone$ Hand"),
        ONE.replace("TgtZone$", "TargetMax$ 2 | TgtZone$"),
        ONE.replace(
            "PumpZone$ Graveyard",
            "PumpZone$ Graveyard | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
