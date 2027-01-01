//! D-144. Ability words and graveyard properties, docs/rules-notes/d144-graveyard.md.
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const FISH: &str = "Name:Test Redfin\nManaCost:U\nTypes:Creature Fish\nPT:1/2\nOracle:";
const CRAB: &str =
    "Name:Test Brass Crab\nManaCost:1 U\nTypes:Legendary Artifact Creature Crab\nPT:1/2\nOracle:";
const BOX: &str = "Name:Test Gilt Case\nManaCost:2\nTypes:Artifact\nOracle:";
const AID: &str = "Name:Test Deep Remedy\nManaCost:1 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TIDE: &str = "Name:Test Black Tide\nManaCost:U\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Falling Mist\nManaCost:U\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![FISH, CRAB, BOX, AID, TIDE, MIST];
    cards.extend_from_slice(extra);
    let tokens = [(
        "u_1_1_test_fish",
        "Name:Test Silverfin Token\nManaCost:no cost\nTypes:Creature Fish\nPT:1/1\nOracle:Text.",
    )];
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &tokens),
        144,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 5]);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn gain(expr: &str) -> String {
    format!(
        "Name:Test Reading Lens\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count${expr}\nOracle:Text."
    )
}

fn yard(sc: &mut Scenario) {
    // Three types of your own, three distinct names, three distinct mana values.
    sc.cards(
        P,
        Zone::Graveyard,
        &["Forest", "Test Brass Crab", "Test Redfin", "Test Redfin"],
    );
    sc.card(Q, Zone::Graveyard, "Test Black Tide");
}

// CR 201.2, 202.3, 205.2. Count the characteristics of matching
// cards, including both types of one artifact creature. Legendary
// and Crab do not count. Overlapping alternatives count once.
#[test]
fn cr_205_2_distinct_graveyard_properties() {
    for (expr, expected) in [
        ("Card.YouOwn$CardTypes", 3),
        ("Card$CardTypes", 4),
        ("Card.YouOwn$DifferentCardManaCost", 3),
        ("Creature.YouOwn$DifferentCardManaCost", 2),
        ("Card.YouOwn$DifferentCardNames", 3),
        ("Artifact.YouOwn,Creature.YouOwn$CardManaCost", 4),
        ("Card.YouOwn$DifferentCardManaCost/Times.2", 6),
        ("Card$CardTypesPermanent", 3),
    ] {
        let spell = gain(&format!("ValidGraveyard {expr}"));
        let mut sc = scene(&[&spell]);
        yard(&mut sc);
        sc.card(P, Zone::Hand, "Test Reading Lens");
        let mut s = Script::new(sc.build());
        s.cast("Test Reading Lens").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + expected, "{expr}");
    }
}

// CR 613.1, 613.8a. A static adds a fourth type in a graveyard.
// It is applied before the modifier and also enables delirium.
#[test]
fn cr_613_1_graveyard_types_in_the_current_walk() {
    let count = "Name:Test Grave Surveyor\nManaCost:U\nTypes:Creature Human Scout\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
        SVar:X:Count$ValidGraveyard Card.YouOwn$CardTypes\nOracle:Text.";
    let check = "Name:Test Grave Warden\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | Condition$ Delirium | AddPower$ 5 | Description$ Text.\nOracle:Text.";
    let grant = "Name:Test Golden Sky\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | AddType$ Enchantment | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[count, check, grant]);
    yard(&mut sc);
    let n = sc.card(P, Zone::Battlefield, "Test Grave Surveyor");
    let a = sc.card(P, Zone::Battlefield, "Test Grave Warden");
    sc.card(P, Zone::Hand, "Test Golden Sky");
    let mut s = Script::new(sc.build());
    let power = |s: &Script| (chars(&s.st, n).power, chars(&s.st, a).power);
    assert_eq!(power(&s), (Some(4), Some(1)));
    s.cast("Test Golden Sky").pay().pass_all();
    assert_eq!(power(&s), (Some(5), Some(6)));
}

// CR 207.2c. A count of cards in one's own graveyard and a
// count of their different types have separate thresholds.
#[test]
fn cr_207_2c_delirium_and_threshold() {
    for (word, expected) in [("Delirium", 5), ("Threshold", 1)] {
        let spell = gain(&format!("{word}.5.1"));
        let mut sc = scene(&[&spell]);
        yard(&mut sc);
        sc.card(P, Zone::Graveyard, "Test Deep Remedy");
        sc.cards(Q, Zone::Graveyard, &["Forest"; 7]);
        sc.cards(
            P,
            Zone::Hand,
            &[
                "Test Reading Lens",
                "Test Reading Lens",
                "Test Reading Lens",
            ],
        );
        let mut s = Script::new(sc.build());
        for n in [expected, expected, 5] {
            let before = s.st.player(P).life;
            s.cast("Test Reading Lens").pay().pass_all();
            assert_eq!(s.st.player(P).life, before + n);
        }
    }
}

// CR 700.4, 608.2i. A token dies even though it is no longer in
// the graveyard when the amount is counted. A creature card already
// there has no significance.
#[test]
fn cr_700_4_token_died_this_turn() {
    let spawn = "Name:Test Silverfin Pool\nManaCost:U\nTypes:Instant\nA:SP$ Token | TokenScript$ u_1_1_test_fish | SpellDescription$ Text.\nOracle:Text.";
    let spell = gain("Morbid.4.1");
    let mut sc = scene(&[&spell, spawn]);
    sc.card(P, Zone::Graveyard, "Test Redfin");
    sc.cards(
        P,
        Zone::Hand,
        &[
            "Test Silverfin Pool",
            "Test Black Tide",
            "Test Reading Lens",
            "Test Reading Lens",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Silverfin Pool").pay().pass_all();
    s.cast("Test Reading Lens").pay().pass_all();
    assert_eq!(s.st.player(P).life, 41);
    s.cast("Test Black Tide").pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Silverfin Token").is_none());
    s.cast("Test Reading Lens").pay().pass_all();
    assert_eq!(s.st.player(P).life, 45);
}

// CR 608.2c. Earlier instructions can establish Morbid.
#[test]
fn cr_608_2c_check_after_an_instruction() {
    let spell = "Name:Test Lost Shoal\nManaCost:U\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature | SubAbility$ Life | SpellDescription$ Text.\n\
        SVar:Life:DB$ GainLife | LifeAmount$ 3 | ConditionCheckSVar$ X\n\
        SVar:X:Count$Morbid.1.0\nOracle:Text.";
    for died in [true, false] {
        let mut sc = scene(&[spell]);
        if died {
            sc.card(Q, Zone::Battlefield, "Test Redfin");
        }
        sc.card(P, Zone::Hand, "Test Lost Shoal");
        let mut s = Script::new(sc.build());
        s.cast("Test Lost Shoal").pay().pass_all();
        assert_eq!(s.st.player(P).life, if died { 43 } else { 40 });
    }
}

// CR 603.4. The trigger checks metalcraft before entering the stack,
// then again when it resolves. Returning one artifact to hand makes
// the second check fail.
#[test]
fn cr_603_4_condition_is_checked_twice() {
    let card = "Name:Test Metal Watch\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Metalcraft$ True | Execute$ Gift | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
    for (n, remove) in [(1, false), (2, false), (2, true)] {
        let mut sc = scene(&[card]);
        let victim = sc.card(P, Zone::Battlefield, "Test Gilt Case");
        if n == 2 {
            sc.card(P, Zone::Battlefield, "Test Gilt Case");
        }
        sc.cards(P, Zone::Hand, &["Test Metal Watch", "Test Falling Mist"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Metal Watch").pay().pass_all();
        assert_eq!(s.st.stack.len(), n - 1);
        if remove {
            s.cast("Test Falling Mist")
                .target_object(victim)
                .pay()
                .pass_all();
        }
        if n == 2 {
            s.pass_all();
        }
        assert_eq!(s.st.player(P).life, if n == 2 && !remove { 45 } else { 40 });
    }
}

// CR 602.5. The fourth card type enables an activation.
#[test]
fn cr_602_5_delirium_as_an_activation_restriction() {
    let card = "Name:Test Metal Shutter\nManaCost:U\nTypes:Artifact\n\
        A:AB$ GainLife | Activation$ Delirium | Cost$ T | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[card]);
    yard(&mut sc);
    let id = sc.card(P, Zone::Battlefield, "Test Metal Shutter");
    sc.card(P, Zone::Hand, "Test Deep Remedy");
    let mut s = Script::new(sc.build());
    let active = |s: &Script| {
        s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==id))
    };
    assert!(!active(&s));
    s.cast("Test Deep Remedy").pay().pass_all();
    assert!(active(&s));
    s.activate("Test Metal Shutter").pay().pass_all();
    assert_eq!(s.st.player(P).life, 45);
}

// CR 608.2h. The resolving spell is no longer in hand. Hellbent
// and metalcraft use the controller's own hand and permanents.
#[test]
fn cr_608_2h_two_conditional_amounts() {
    for (word, benefit) in [("Hellbent", true), ("Metalcraft", false)] {
        for n in [0, 1] {
            let spell = gain(&format!("{word}.4.1"));
            let mut sc = scene(&[&spell]);
            sc.cards(P, Zone::Battlefield, &["Test Gilt Case", "Test Gilt Case"]);
            sc.card(Q, Zone::Battlefield, "Test Gilt Case");
            sc.card(Q, Zone::Hand, "Forest");
            if n > 0 {
                sc.card(P, Zone::Hand, "Forest");
                sc.card(P, Zone::Battlefield, "Test Gilt Case");
            }
            sc.card(P, Zone::Hand, "Test Reading Lens");
            let mut s = Script::new(sc.build());
            s.cast("Test Reading Lens").pay().pass_all();
            assert_eq!(
                s.st.player(P).life,
                if (n == 0) == benefit { 44 } else { 41 }
            );
        }
    }
}

#[test]
fn cr_608_2c_named_condition_applies_to_one_link() {
    let card = "Name:Test Metal Toll\nManaCost:U\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 3 | Condition$ Delirium | SubAbility$ Gift | SpellDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    for ready in [true, false] {
        let mut sc = scene(&[card]);
        yard(&mut sc);
        if ready {
            sc.card(P, Zone::Graveyard, "Test Deep Remedy");
        }
        sc.card(P, Zone::Hand, "Test Metal Toll");
        let mut s = Script::new(sc.build());
        s.cast("Test Metal Toll").pay().pass_all();
        assert_eq!(s.st.player(P).life, if ready { 45 } else { 42 });
    }
}

#[test]
fn refuse_unknown_properties_and_incomplete_or_combined_conditions() {
    for e in [
        "ValidGraveyard Card.YouOwn$Mystery",
        "ValidGraveyard Card.YouOwn$DifferentCardManaCost$Other",
        "ValidGraveyard Card.YouOwn$DifferentCardPower",
        "ValidGraveyard Creature.YouOwn,$CardTypes",
        "ValidGraveyard $CardTypes",
        "Delirium.1",
        "Threshold.1.2.3",
        "Morbid.Another.1",
        "Hellbent.1.-1",
        "Metalcraft.1.2/Times.N",
        "Unknown.1.2",
    ] {
        assert!(!forge_test_blockers(&gain(e)).is_empty(), "{e}");
    }
    let trigger = "Name:Test Faulty Watch\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Delirium$ True | Execute$ Gift | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
    for replacement in [
        "Delirium$ False",
        "Threshold$ True | Metalcraft$ True",
        "Delirium$ True | IsPresent$ Creature.YouCtrl",
        "Delirium$ Maybe",
    ] {
        let card = trigger.replace("Delirium$ True", replacement);
        assert!(!forge_test_blockers(&card).is_empty(), "{replacement}");
    }
}

// CR 202.3, 601.2f. Different mana values among instant and
// sorcery cards reduce this spell. Duplicates count only once.
#[test]
fn cr_601_2f_reduction_for_different_mana_values() {
    let card = "Name:Test Singing Codex\nManaCost:8 U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
        SVar:X:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn$DifferentCardManaCost/Times.2\nOracle:Text.";
    for different in [true, false] {
        let mut sc = scene(&[card]);
        sc.cards(
            P,
            Zone::Graveyard,
            &["Test Deep Remedy", "Test Deep Remedy", "Forest"],
        );
        sc.card(
            if different { P } else { Q },
            Zone::Graveyard,
            "Test Black Tide",
        );
        sc.card(P, Zone::Hand, "Test Singing Codex");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Singing Codex"), different);
        if different {
            s.cast("Test Singing Codex").pay().pass_all();
            assert!(s.find(P, Zone::Battlefield, "Test Singing Codex").is_some());
        }
    }
}

// CR 205.2a, 110.4. Kindred is a card type but not a permanent type.
#[test]
fn cr_110_4_kindred_is_no_permanent_type() {
    let bond = "Name:Test Shoal Bond\nManaCost:U\nTypes:Kindred Enchantment Fish\nOracle:";
    for (which, n) in [("CardTypes", 2), ("CardTypesPermanent", 1)] {
        let spell = gain(&format!("ValidGraveyard Card.YouOwn${which}"));
        let mut sc = scene(&[&spell, bond]);
        sc.card(P, Zone::Graveyard, "Test Shoal Bond");
        sc.card(P, Zone::Hand, "Test Reading Lens");
        let mut s = Script::new(sc.build());
        s.cast("Test Reading Lens").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + n);
    }
}
