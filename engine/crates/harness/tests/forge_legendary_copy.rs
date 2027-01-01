//! D-495. CR 205.4, 704.5j, 707.9b, 722.2a. Invented scripts.
use card_model::{CounterKind, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WELL: &str = "Name:Test Silver Well\nManaCost:no cost\nTypes:Land Planet\nK:Station:3\n\
    S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE3_CHARGE | AddAbility$ Cast | Description$ STATION 3+ Text.\n\
    SVar:Cast:AB$ CopyPermanent | Cost$ T | ValidTgts$ Artifact.YouCtrl,Enchantment.YouCtrl | Defined$ Targeted | AddTypes$ Legendary | SorcerySpeed$ True | SpellDescription$ Text.\n\
    Oracle:Station\\nSTATION 3+\\n{T}: Create a token that's a copy of target artifact or enchantment you control, except it's legendary. Activate only as a sorcery.";
const HORN: &str = "Name:Test Ice Horn\nManaCost:2\nTypes:Snow Artifact\nOracle:";
const WISH: &str = "Name:Test Night Wish\nManaCost:1\nTypes:Enchantment\nOracle:";
const LIFT: &str = "Name:Test Tide Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Double Bell\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup(charge: u32) -> (Script, ObjectId, ObjectId, ObjectId) {
    let catalog = forge_test_catalog(&[WELL, HORN, WISH, LIFT, COPY], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 495);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    let well = sc.card(A, Battlefield, "Test Silver Well");
    let horn = sc.card(A, Battlefield, "Test Ice Horn");
    let wish = sc.card(A, Battlefield, "Test Night Wish");
    sc.card(B, Battlefield, "Test Ice Horn");
    sc.cards(A, Hand, &["Test Tide Shift", "Test Double Bell"]);
    sc.counters(well, CounterKind::CHARGE, charge);
    sc.turn(A, Step::PrecombatMain);
    (Script::new(sc.build()), well, horn, wish)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn copy_option(o: &OptionDesc, well: ObjectId) -> bool {
    matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==well && ability.granted)
}

#[test]
fn only_the_granted_ability_targets_a_controlled_artifact_or_enchantment() {
    let (s, well, _, _) = setup(2);
    assert!(!s.has(|_, o| copy_option(o, well)));
    let (mut s, well, horn, wish) = setup(3);
    let text = rules_text(s.st.catalog.get(s.st.object(well).card)).join(" / ");
    assert!(
        text.contains("legendary") && text.to_lowercase().contains("station"),
        "{text}"
    );
    s.pick("make copy", |_, o| copy_option(o, well));
    assert_eq!(s.options().len(), 2);
    for id in [horn, wish] {
        assert!(s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(id)
            }));
    }
    s.target_object(wish).pass_all();
    assert!(s.st.object(well).tapped);
    assert_eq!(tokens(&s).len(), 1);
    assert!(
        chars(&s.st, tokens(&s)[0])
            .supertypes
            .contains(&Supertype::Legendary)
    );
    assert!(
        !chars(&s.st, wish)
            .supertypes
            .contains(&Supertype::Legendary)
    );
}

#[test]
fn a_second_copy_inherits_the_supertype_and_the_legend_rule_ignores_the_original() {
    let (mut s, well, horn, _) = setup(5);
    s.pick("make copy", |_, o| copy_option(o, well))
        .target_object(horn)
        .pass_all();
    let first = tokens(&s)[0];
    let types = chars(&s.st, first).supertypes;
    assert!(types.contains(&Supertype::Snow) && types.contains(&Supertype::Legendary));
    s.cast("Test Double Bell").target_object(first).pass_all();
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| *o == OptionDesc::Card { card: horn }));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pick("keep first", |_, o| *o == OptionDesc::Card { card: first });
        assert_eq!(tokens(game), [first]);
        assert_eq!(game.st.object(horn).zone, Battlefield);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn losing_the_source_keeps_the_copy_but_losing_the_only_target_does_not() {
    for bounce_source in [false, true] {
        let (mut s, well, horn, _) = setup(3);
        s.pick("make copy", |_, o| copy_option(o, well))
            .target_object(horn);
        assert!(!s.has(|_, o| copy_option(o, well)));
        s.cast("Test Tide Shift")
            .target_object(if bounce_source { well } else { horn })
            .pass_all()
            .pass_all();
        assert_eq!(tokens(&s).len(), usize::from(bounce_source));
    }
}

#[test]
fn conflicting_and_ambiguous_copy_instructions_stay_blocked() {
    for replacement in [
        "Defined$ Self",
        "Defined$ Targeted | TargetMax$ 2",
        "Defined$ Targeted | NonLegendary$ True",
        "Defined$ Targeted | TgtZone$ Graveyard",
        "Defined$ Targeted | RemoveCardTypes$ True",
    ] {
        assert!(
            !forge_test_blockers(&WELL.replace("Defined$ Targeted", replacement)).is_empty(),
            "{replacement}"
        );
    }
}
