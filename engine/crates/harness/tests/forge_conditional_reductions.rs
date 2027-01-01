//! D-157. Conditional discounts, docs/rules-notes/d157-conditional-reductions.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const CRAB: &str =
    "Name:Test Brass Crab\nManaCost:U\nTypes:Artifact Creature Crab\nPT:2/2\nOracle:";
const CASE: &str = "Name:Test Battery Case\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Green Gift\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str], islands: usize) -> Scenario {
    let mut cards = vec![CRAB, CASE, GIFT];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        157,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &vec!["Island"; islands]);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn reduction(amount: u32, fields: &str) -> String {
    format!(
        "S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ {amount} | {fields}"
    )
}

fn remedy(rules: &str) -> String {
    format!(
        "Name:Test Evening Aid\nManaCost:2 U\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n{rules}\nOracle:Text."
    )
}

#[test]
fn cr_601_2f_finished_power_and_controller() {
    let spell = remedy(&reduction(2, "IsPresent$ Creature.YouCtrl+powerGE3"));
    for (controller, larger) in [(P, false), (Q, true), (P, true)] {
        let mut sc = scene(&[&spell], 1);
        let id = sc.card(controller, Zone::Battlefield, "Test Brass Crab");
        if larger {
            sc.counters(id, CounterKind::PlusOne, 1);
        }
        sc.card(P, Zone::Hand, "Test Evening Aid");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Evening Aid"), controller == P && larger);
        if s.can_cast("Test Evening Aid") {
            s.cast("Test Evening Aid").pay().pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn cr_118_7a_independent_reductions_can_share_a_permanent_and_leave_colored_mana_due() {
    let spell = remedy(&format!(
        "{}\n{}",
        reduction(1, "IsPresent$ Artifact.YouCtrl"),
        reduction(2, "IsPresent$ Creature.YouCtrl | Secondary$ True")
    ));
    for (land, can_pay) in [("Forest", false), ("Island", true)] {
        let mut sc = scene(&[&spell], 0);
        sc.cards(P, Zone::Battlefield, &["Test Brass Crab", land]);
        sc.card(P, Zone::Hand, "Test Evening Aid");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Evening Aid"), can_pay);
        if can_pay {
            s.cast("Test Evening Aid").pay().pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn cr_601_2g_sacrificing_the_enabling_permanent_for_mana_keeps_the_price() {
    let spell = remedy(&reduction(2, "IsPresent$ Artifact.YouCtrl"));
    let mut sc = scene(&[&spell], 0);
    sc.card(P, Zone::Battlefield, "Test Battery Case");
    sc.card(P, Zone::Hand, "Test Evening Aid");
    let mut s = Script::new(sc.build());
    s.cast("Test Evening Aid").pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Battery Case").is_some());
    assert_eq!(s.st.player(P).life, 42);
}

#[test]
fn cr_601_2a_flashback_price_excludes_this_instant_from_delirium() {
    let spell = remedy(&format!(
        "K:Flashback:2 U\n{}",
        reduction(2, "Condition$ Delirium")
    ));
    for fourth in [false, true] {
        let mut sc = scene(&[&spell], 1);
        sc.cards(
            P,
            Zone::Graveyard,
            &["Test Evening Aid", "Test Brass Crab", "Forest"],
        );
        if fourth {
            sc.card(P, Zone::Graveyard, "Test Green Gift");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Evening Aid"), fourth);
        assert!(s.find(P, Zone::Graveyard, "Test Evening Aid").is_some());
        if fourth {
            s.cast_with("Test Evening Aid").pay().pass_all();
            assert!(s.find(P, Zone::Exile, "Test Evening Aid").is_some());
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn cr_601_2a_hand_and_graveyard_thresholds() {
    for (fields, zone, eligible_empty) in [
        ("Condition$ Hellbent", Zone::Hand, true),
        (
            "IsPresent$ Land.YouOwn | PresentZone$ Hand | PresentCompare$ EQ0",
            Zone::Hand,
            true,
        ),
        (
            "IsPresent$ Land.YouOwn | PresentZone$ Graveyard | PresentCompare$ GE2",
            Zone::Graveyard,
            false,
        ),
    ] {
        let spell = remedy(&reduction(2, fields));
        for empty in [false, true] {
            let mut sc = scene(&[&spell], 1);
            sc.card(P, Zone::Hand, "Test Evening Aid");
            sc.cards(Q, zone, &["Forest"; 2]);
            if !empty {
                sc.cards(P, zone, &["Forest"; 2]);
            }
            let s = Script::new(sc.build());
            assert_eq!(
                s.can_cast("Test Evening Aid"),
                empty == eligible_empty,
                "{fields}"
            );
        }
    }
}

#[test]
fn cr_601_2i_previous_spells_exclude_the_current_spell() {
    let spell = remedy(&format!(
        "{}\nSVar:N:Count$ThisTurnCast_Card.YouCtrl",
        reduction(2, "CheckSVar$ N | SVarCompare$ EQ1")
    ));
    let mut sc = scene(&[&spell], 1);
    sc.cards(
        P,
        Zone::Hand,
        &["Test Evening Aid", "Test Green Gift", "Test Green Gift"],
    );
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Evening Aid"));
    s.cast("Test Green Gift").pay().pass_all();
    assert!(s.can_cast("Test Evening Aid"));
    s.cast("Test Green Gift").pay().pass_all();
    assert!(!s.can_cast("Test Evening Aid"));
}

#[test]
fn cr_601_2f_reducer_checks_its_source_and_which_spell_is_being_cast() {
    let book = "Name:Test Closed Book\nManaCost:2\nTypes:Artifact\n\
        S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 2 | IsPresent$ Card.Self+tapped\nOracle:";
    let spell = remedy("");
    let other = "Name:Test Harbor Seal\nManaCost:2 U\nTypes:Creature Seal\nPT:1/3\nOracle:";
    for (who, tapped) in [(P, false), (Q, true), (P, true)] {
        let mut sc = scene(&[&spell, book, other], 1);
        let id = sc.card(who, Zone::Battlefield, "Test Closed Book");
        if tapped {
            sc.tapped(id);
        }
        sc.cards(P, Zone::Hand, &["Test Evening Aid", "Test Harbor Seal"]);
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Evening Aid"), who == P && tapped);
        assert!(!s.can_cast("Test Harbor Seal"));
    }
}

#[test]
fn refuse_unknown_or_mixed_checks_and_unimplemented_discounts() {
    for fields in [
        "Condition$ Undocumented",
        "Condition$ Threshold | IsPresent$ Crab.YouCtrl",
        "Condition$ Delirium | Color$ U",
        "IsPresent$ Land.OppOwn | PresentZone$ Hand",
        "IsPresent$ Artifact.YouCtrl | CheckSVar$ 1",
        "IsPresent$ Artifact.YouCtrl | Secondary$ Sometimes",
        "ValidTarget$ Creature",
        "IsPresent$ Creature.YouCtrl | Relative$ True",
        "CheckSVar$ Missing",
    ] {
        let spell = remedy(&reduction(2, fields));
        assert!(!forge_test_blockers(&spell).is_empty(), "{fields}");
    }
}

// CR 601.2a, f, 613.4a. The condition can depend on a zone through
// another object's power even when it never explicitly checks that zone.
#[test]
fn price_sees_the_power_after_the_spell_leaves_hand() {
    let hand = "Name:Test Shelf Reader\nManaCost:U\nTypes:Creature Wizard\nPT:*/3\n\
        S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | Description$ Text.\n\
        SVar:X:Count$CardsInYourHand\nOracle:Text.";
    let spell = remedy(&reduction(2, "IsPresent$ Creature.YouCtrl+powerGE1"));
    for another in [false, true] {
        let mut sc = scene(&[&spell, hand], 1);
        sc.card(P, Zone::Battlefield, "Test Shelf Reader");
        sc.card(P, Zone::Hand, "Test Evening Aid");
        if another {
            sc.card(P, Zone::Hand, "Test Green Gift");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Evening Aid"), another);
        if another {
            s.cast("Test Evening Aid").pay().pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn cr_601_2f_a_variable_reduction_does_not_count_the_spell_either() {
    let spell = remedy(
        "S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ N\n\
        SVar:N:Count$CardsInYourHand",
    );
    for extra in [1, 2] {
        let mut sc = scene(&[&spell], 1);
        sc.card(P, Zone::Hand, "Test Evening Aid");
        sc.cards(P, Zone::Hand, &vec!["Test Green Gift"; extra]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Evening Aid"), extra == 2);
        if extra == 2 {
            s.cast("Test Evening Aid").pay().pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

// D-225. A discount uses the same filter on the spell being announced
// and on each earlier cast, with the characteristics at that time.
const WORKSHOP: &str = "Name:Test Workshop\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | ValidCard$ Card.Artifact | Activator$ You | Type$ Spell | OnlyFirstSpell$ True | Amount$ 1\nOracle:Text.";

#[test]
fn a_countered_first_artifact_still_counts_until_the_next_turn() {
    const COUNTER: &str = "Name:Test Tip Over\nManaCost:0\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[WORKSHOP, COUNTER], 0);
    sc.card(P, Zone::Battlefield, "Test Workshop");
    sc.cards(
        P,
        Zone::Hand,
        &["Test Green Gift", "Test Battery Case", "Test Battery Case"],
    );
    sc.card(Q, Zone::Hand, "Test Tip Over");
    let mut s = Script::new(sc.build());
    s.cast("Test Green Gift").pay().pass_all();
    s.cast("Test Battery Case").pay();
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Tip Over")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Battery Case").is_some());
    assert!(!s.can_cast("Test Battery Case"));
    let mut opponent_turn = false;
    for _ in 0..80 {
        if s.st.turn.active == Q {
            opponent_turn = true;
        }
        if opponent_turn && s.st.turn.active == P && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass();
    }
    assert!(opponent_turn && s.can_cast("Test Battery Case"));
}

#[test]
fn earlier_casts_count_before_the_reducer_enters_but_only_for_the_caster() {
    const FREE: &str = "Name:Test Free Gear\nManaCost:0\nTypes:Artifact\nK:Flash\nOracle:";
    for who in [P, Q] {
        let mut sc = scene(&[WORKSHOP, FREE], 0);
        sc.cards(P, Zone::Hand, &["Test Workshop", "Test Battery Case"]);
        sc.card(who, Zone::Hand, "Test Free Gear");
        let mut s = Script::new(sc.build());
        if who == Q {
            s.pass();
        }
        s.cast("Test Free Gear").pay().pass_all();
        s.cast("Test Workshop").pay().pass_all();
        assert_eq!(s.can_cast("Test Battery Case"), who == Q);
    }
}

#[test]
fn first_face_down_spell_uses_the_announced_face_and_cast_time_status() {
    use engine_core::OptionDesc;
    let mask = WORKSHOP
        .replace("Card.Artifact", "Creature.faceDown")
        .replace("Amount$ 1", "Amount$ 3");
    let bird = "Name:Test Tiny Wren\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Morph:0\nOracle:";
    let fish =
        "Name:Test Large Sturgeon\nManaCost:5\nTypes:Creature Fish\nPT:4/5\nK:Disguise:0\nOracle:";
    let mut sc = scene(&[&mask, bird, fish], 0);
    sc.card(P, Zone::Battlefield, "Test Workshop");
    sc.cards(
        P,
        Zone::Hand,
        &["Test Tiny Wren", "Test Tiny Wren", "Test Large Sturgeon"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Tiny Wren").pay().pass_all();
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastFaceDown { .. }))
            .count(),
        2
    );
    s.pick("first face down", |_, o| {
        matches!(o, OptionDesc::CastFaceDown { .. })
    })
    .pay()
    .pass_all();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFaceDown { .. })));
    s.pick("turn up", |_, o| matches!(o, OptionDesc::TurnFaceUp { .. }))
        .pay();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFaceDown { .. })));
}

#[test]
fn a_first_spell_discount_must_match_the_exact_scope() {
    for bad in [
        "OnlyFirstSpell$ False",
        "OnlyFirstSpell$ True | ValidSpell$ Spell",
        "OnlyFirstSpell$ True | Condition$ Threshold",
        "OnlyFirstSpell$ True | EffectZone$ All",
        "OnlyFirstSpell$ True | ValidTarget$ Creature",
    ] {
        assert!(
            !forge_test_blockers(&WORKSHOP.replace("OnlyFirstSpell$ True", bad)).is_empty(),
            "{bad}"
        );
    }
    for invalid in ["Card.Self", "Creature.tapped", "Creature.YouCtrl"] {
        assert!(
            !forge_test_blockers(&WORKSHOP.replace("Card.Artifact", invalid)).is_empty(),
            "{invalid}"
        );
    }
    assert!(!forge_test_blockers(&WORKSHOP.replace("Activator$ You | ", "")).is_empty());
}

const NEST: &str = "Name:Test Wind Nest\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | ValidCard$ Creature.nonBat+withFlying+YouCtrl | Type$ Spell | Activator$ You | Amount$ 1 | Condition$ PlayerTurn | CheckSVar$ X | SVarCompare$ EQ0\n\
    SVar:X:Count$ThisTurnCast_Creature.nonBat+withFlying+YouCtrl\nOracle:Text.";
const FOX: &str =
    "Name:Test Wind Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Flying\nK:Flash\nOracle:Text.";

#[test]
fn cr_601_2f_first_eligible_flying_spell_even_when_countered() {
    let bat = FOX
        .replace("Wind Fox", "Wind Bat")
        .replace("Creature Fox", "Creature Bat")
        .replace("ManaCost:1", "ManaCost:0");
    let ground = FOX
        .replace("Wind Fox", "Ground Fox")
        .replace("K:Flying\n", "")
        .replace("ManaCost:1", "ManaCost:0");
    let changeling = FOX
        .replace("Wind Fox", "Wind Twin")
        .replace("K:Flash", "K:Changeling")
        .replace("ManaCost:1", "ManaCost:0");
    const COUNTER: &str = "Name:Test Tip Over\nManaCost:0\nTypes:Instant\n\
        A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[NEST, FOX, &bat, &ground, &changeling, COUNTER], 0);
    let nest = sc.card(P, Zone::Battlefield, "Test Wind Nest");
    sc.cards(
        P,
        Zone::Hand,
        &[
            "Test Wind Bat",
            "Test Ground Fox",
            "Test Wind Twin",
            "Test Wind Fox",
            "Test Wind Fox",
        ],
    );
    sc.card(Q, Zone::Hand, "Test Tip Over");
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(nest)).join(" ");
    assert!(
        words.contains("non-Bat creature spell with flying")
            && words.contains("each of your turns"),
        "{words}"
    );
    for name in ["Test Wind Bat", "Test Ground Fox", "Test Wind Twin"] {
        s.cast(name).pay().pass_all();
    }
    s.cast("Test Wind Fox").pay();
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Tip Over")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Wind Fox").is_some());
    assert!(!s.can_cast("Test Wind Fox"));
    let mut seen_other = false;
    for _ in 0..80 {
        if s.st.turn.active == Q {
            seen_other = true;
        }
        if seen_other && s.st.turn.active == P && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass();
    }
    assert!(seen_other && s.can_cast("Test Wind Fox"));
}

#[test]
fn cr_601_2f_first_flyer_checks_caster_history_and_turn() {
    let free = FOX
        .replace("Wind Fox", "Wind Kit")
        .replace("ManaCost:1", "ManaCost:0");
    let bat = FOX
        .replace("Wind Fox", "Sky Bat")
        .replace("Creature Fox", "Creature Bat");
    let ground = FOX
        .replace("Wind Fox", "Walk Fox")
        .replace("K:Flying\n", "");
    for who in [P, Q] {
        let mut sc = scene(&[NEST, FOX, &free, &bat, &ground], 0);
        sc.cards(
            P,
            Zone::Hand,
            &[
                "Test Wind Nest",
                "Test Wind Fox",
                "Test Sky Bat",
                "Test Walk Fox",
            ],
        );
        sc.card(who, Zone::Hand, "Test Wind Kit");
        let mut s = Script::new(sc.build());
        if who == Q {
            s.pass();
        }
        s.cast("Test Wind Kit").pay().pass_all();
        s.cast("Test Wind Nest").pay().pass_all();
        assert_eq!(s.can_cast("Test Wind Fox"), who == Q);
        assert!(!s.can_cast("Test Sky Bat"));
        assert!(!s.can_cast("Test Walk Fox"));
    }
    for islands in [0, 1] {
        let mut sc = scene(&[NEST, FOX], islands);
        sc.turn(Q, Step::PrecombatMain);
        sc.card(P, Zone::Battlefield, "Test Wind Nest");
        sc.card(P, Zone::Hand, "Test Wind Fox");
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.can_cast("Test Wind Fox"), islands == 1);
    }
}

#[test]
fn refuse_mismatched_first_flyer_checks() {
    for bad in [
        NEST.replacen("nonBat", "nonFox", 1),
        NEST.replace("nonBat", "nonOtherworldly"),
        NEST.replace("EQ0", "GE0"),
        NEST.replace("PlayerTurn", "NotPlayerTurn"),
        NEST.replace("Count$ThisTurnCast", "Count$LastTurnCast"),
        NEST.replace("Activator$ You", "Activator$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
