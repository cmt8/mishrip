//! D-240. Invented cards. See docs/rules-notes/d240-party.md.
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{Event, GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Pathseeker\nManaCost:W\nTypes:Creature Cleric\nPT:*/3\n\
    S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | Description$ Text.\n\
    SVar:X:Count$Party\nOracle:Text.";
const CROWN: &str = "Name:Test Crown\nManaCost:4\nTypes:Artifact\n\
    S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
    SVar:X:Count$Party\nOracle:Text.";
const FEAST: &str = "Name:Test Victory Feast\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
    SVar:X:Count$Party/Twice\nOracle:Text.";
const WATCH: &str = "Name:Test Homecoming\nManaCost:1\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | CheckSVar$ X | SVarCompare$ EQ4 | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 5\nSVar:X:Count$Party\nOracle:Text.";
const DISMISS: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                GUIDE,
                CROWN,
                FEAST,
                WATCH,
                DISMISS,
                "Name:Test Wildcard\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling",
                "Name:Test Apprentice\nManaCost:0\nTypes:Creature Cleric Rogue\nPT:1/1\nOracle:",
                "Name:Test Dancer\nManaCost:0\nTypes:Creature Rogue Warrior\nPT:1/1\nOracle:",
                "Name:Test Scholar\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\nOracle:",
                "Name:Test Scout\nManaCost:0\nTypes:Creature Scout\nPT:1/1\nOracle:",
            ],
            &[],
        ),
        240,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn one_member_per_role_even_with_changeling_and_duplicate_creature_types() {
    for (group, expected) in [
        (vec!["Test Scout"], 0),
        (vec!["Test Wildcard"], 1),
        (
            vec!["Test Apprentice", "Test Apprentice", "Test Apprentice"],
            2,
        ),
        (vec!["Test Apprentice", "Test Scholar", "Test Wildcard"], 3),
        (
            vec![
                "Test Wildcard",
                "Test Apprentice",
                "Test Dancer",
                "Test Pathseeker",
            ],
            4,
        ),
        (vec!["Test Wildcard"; 5], 4),
    ] {
        let mut sc = setup();
        sc.cards(A, Battlefield, &group);
        sc.cards(B, Battlefield, &["Test Wildcard"; 4]);
        sc.card(A, Hand, "Test Wildcard");
        sc.cards(A, Hand, &["Test Crown", "Test Victory Feast"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Crown"), expected == 4, "{group:?}");
        s.cast("Test Victory Feast").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 + expected * 2, "{group:?}");
    }
}

#[test]
fn the_best_assignment_is_independent_of_battlefield_order() {
    for reverse in [false, true] {
        let mut sc = setup();
        let mut members = [
            "Test Wildcard",
            "Test Dancer",
            "Test Apprentice",
            "Test Pathseeker",
        ];
        if reverse {
            members.reverse();
        }
        sc.cards(A, Battlefield, &members);
        sc.cards(A, Hand, &["Test Crown", "Test Dismiss"]);
        let mut s = Script::new(sc.build());
        let guide = s.find(A, Battlefield, "Test Pathseeker").unwrap();
        assert_eq!(chars(&s.st, guide).power, Some(4));
        assert!(s.can_cast("Test Crown"));
        s.cast("Test Dismiss")
            .target("Test Wildcard")
            .pay()
            .pass_all();
        assert_eq!(chars(&s.st, guide).power, Some(3));
        assert!(!s.can_cast("Test Crown"));
    }
}

#[test]
fn the_fourth_party_member_can_trigger_the_bonus_but_it_is_rechecked() {
    for dismiss in [false, true] {
        let mut sc = setup();
        let watch = sc.card(A, Battlefield, "Test Homecoming");
        sc.cards(
            A,
            Battlefield,
            &["Test Apprentice", "Test Dancer", "Test Pathseeker"],
        );
        sc.cards(A, Hand, &["Test Scholar", "Test Scout", "Test Dismiss"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Scout").pay().pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Scholar").pay().pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==watch)),
            1
        );
        if dismiss {
            s.cast("Test Dismiss")
                .target("Test Scholar")
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if dismiss { 40 } else { 45 });
    }
}

#[test]
fn a_qualifier_cannot_change_whose_party_is_counted_silently() {
    for f in ["PartyOpponent", "Party.Other", "Party$Targeted"] {
        assert!(
            !forge_test_blockers(&FEAST.replace("Count$Party", &format!("Count${f}"))).is_empty()
        );
    }
}

const FOUR: &str = "Name:Test Guide\nManaCost:G\nTypes:Creature Elf\nPT:2/2\n\
    S:Mode$ Continuous | Affected$ Card.Self | CharacteristicDefining$ True | AddType$ Cleric & Rogue & Warrior & Wizard | Description$ Text.\nOracle:Text.";

#[test]
fn printed_extra_types_apply_in_every_zone_and_do_not_fill_four_slots() {
    use engine_core::zones::Zone::{Exile, Graveyard, Library};
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOUR, GUIDE, FEAST], &[]),
        240,
    );
    sc.turn(A, Step::PrecombatMain);
    let ids =
        [Battlefield, Hand, Graveyard, Library, Exile].map(|zone| sc.card(A, zone, "Test Guide"));
    let guide = sc.card(A, Battlefield, "Test Pathseeker");
    sc.card(A, Hand, "Test Victory Feast");
    let mut s = Script::new(sc.build());
    for id in ids {
        let c = chars(&s.st, id);
        for t in ["Cleric", "Rogue", "Warrior", "Wizard", "Elf"] {
            assert!(c.has_subtype(t), "{t}");
        }
        assert!(!c.has_subtype("Goblin"));
    }
    assert_eq!(chars(&s.st, guide).power, Some(2));
    s.cast("Test Victory Feast").pay().pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn setting_a_copys_creature_types_replaces_the_definition_only_on_that_copy() {
    const COPY: &str = "Name:Test Portrait\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let frog = COPY
        .replace("Test Portrait", "Test Sketch")
        .replace("ValidTgts$", "SetCreatureTypes$ Frog | ValidTgts$");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOUR, COPY, &frog], &[]),
        240,
    );
    sc.turn(A, Step::PrecombatMain);
    let original = sc.card(A, Battlefield, "Test Guide");
    sc.cards(A, Hand, &["Test Portrait", "Test Sketch"]);
    let mut s = Script::new(sc.build());
    for (name, defined) in [("Test Portrait", true), ("Test Sketch", false)] {
        s.cast(name).target_object(original).pay().pass_all();
        let new = *s.st.zones.battlefield.last().unwrap();
        assert!(s.st.object(new).is_token);
        let c = chars(&s.st, new);
        assert_eq!(c.has_subtype("Wizard"), defined);
        assert_eq!(c.has_subtype("Frog"), !defined);
        assert_eq!(c.abilities.len(), usize::from(defined));
    }
    assert!(chars(&s.st, original).has_subtype("Wizard"));
}

#[test]
fn reject_a_conditional_or_noncreature_subtype_definition() {
    for (from, to) in [
        ("Wizard", "Island"),
        ("Card.Self", "Creature.YouCtrl"),
        ("AddType$", "Condition$ Threshold | AddType$"),
    ] {
        assert!(
            !forge_test_blockers(&FOUR.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
