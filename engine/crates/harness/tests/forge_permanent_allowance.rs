//! D-883. One shared graveyard permission and the granted trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Gray Arch";
const ARCH: &str = "Name:Test Gray Arch\nManaCost:4\nTypes:Artifact\n\
 S:Mode$ Continuous | AffectedZone$ Graveyard | EffectZone$ Battlefield | Condition$ PlayerTurn | MayPlayLimit$ 1 | MayPlay$ True | Affected$ Permanent.YouOwn+cmcLE4,Land.YouOwn | ValidAfterStack$ Spell.cmcLE4 | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidSA$ Spell.MayPlaySource | TriggerZones$ Battlefield | Static$ True | Execute$ Add | Secondary$ True | TriggerDescription$ Text.\n\
 T:Mode$ LandPlayed | ValidCard$ Land | ValidSA$ SpellAbility.MayPlaySource | TriggerZones$ Battlefield | Static$ True | Execute$ Add | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Add:DB$ Animate | Defined$ TriggeredCardLKICopy | Triggers$ Lost | Duration$ Permanent\n\
 SVar:Lost:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Gone | TriggerDescription$ Text.\n\
 SVar:Gone:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredNewCardLKICopy | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const RING: &str = "Name:Test Slate Ring\nManaCost:0\nTypes:Artifact\nOracle:";
const EXPENSIVE: &str = "Name:Test Slate Hill\nManaCost:5\nTypes:Artifact\nOracle:";
const XX: &str = "Name:Test Slate Cube\nManaCost:X X 1\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Erode\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Gather Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Slate Gate\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Card.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ARCH, RING, EXPENSIVE, XX, KILL, RETURN, GATE], &[]),
        883,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can_land(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::GraveyardPlay { .. }))
}
fn can_spell(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}

#[test]
fn both_choices_spend_one_shared_use_and_grant_a_trigger() {
    for land in [true, false] {
        for rescue in [true, false] {
            let mut sc = scene();
            sc.cards(A, Graveyard, &["Mountain", "Test Slate Ring"]);
            sc.cards(A, Hand, &["Test Erode", "Test Gather Dust"]);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
            assert!(
                text.contains("land")
                    && text.contains("mana value 4 or less")
                    && text.contains("gain 3 life"),
                "{text}"
            );
            assert!(can_land(&s) && can_spell(&s));
            let name = if land { "Mountain" } else { "Test Slate Ring" };
            if land {
                s.pick("land", |_, o| matches!(o, OptionDesc::GraveyardPlay { .. }));
                assert_eq!(s.st.player(A).lands_played_this_turn, 1);
            } else {
                s.pick("spell", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
                assert_eq!(s.st.stack.len(), 1);
                s.pass_all();
            }
            assert!(s.find(A, Battlefield, name).is_some());
            assert!(!can_land(&s) && !can_spell(&s));
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.cast("Test Erode").target(name).pass_all();
            assert!(s.find(A, Graveyard, name).is_some());
            assert_eq!(s.st.stack.len(), 1);
            if rescue {
                s.cast("Test Gather Dust").target(name).pass_all();
            }
            s.pass_all();
            assert!(s.find(A, if rescue { Hand } else { Exile }, name).is_some());
            assert_eq!(s.st.player(A).life, 23);
        }
    }
}
#[test]
fn respect_mana_value_including_every_x() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.cards(
        A,
        Graveyard,
        &["Test Slate Hill", "Test Slate Cube", "Test Gather Dust"],
    );
    sc.card(B, Graveyard, "Test Slate Ring");
    let mut s = Script::new(sc.build());
    let spells: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(s.name(*card)),
            _ => None,
        })
        .collect();
    assert_eq!(spells, ["Test Slate Cube"]);
    s.pick("cube", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(2)).is_err());
    assert_eq!(hash, s.st.state_hash());
    s.respond(Response::Number(1)).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Slate Cube").is_some());
}
#[test]
fn a_separate_cast_does_not_use_the_shared_grant_or_create_the_death_trigger() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Slate Gate");
    sc.cards(A, Graveyard, &["Test Slate Ring", "Mountain"]);
    sc.card(A, Hand, "Test Erode");
    let mut s = Script::new(sc.build());
    s.cast("Test Slate Ring")
        .pass_all()
        .cast("Test Erode")
        .target("Test Slate Ring")
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(can_spell(&s) && can_land(&s));
    assert_eq!(s.st.player(A).life, 20);
}
#[test]
fn no_extra_land_play() {
    let mut sc = scene();
    sc.card(A, Hand, "Island");
    sc.cards(A, Graveyard, &["Mountain", "Test Slate Ring"]);
    let mut s = Script::new(sc.build());
    s.pick("normal land", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    assert!(!can_land(&s) && can_spell(&s));
}
#[test]
fn reject_unmatched_uses_zones_prices_and_triggers() {
    for (old, new) in [
        ("Spell.cmcLE4", "Spell.cmcLE3"),
        ("Permanent.YouOwn+cmcLE4", "Creature.YouOwn+cmcLE4"),
        ("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        ("SpellAbility.MayPlaySource", "SpellAbility"),
        ("Condition$ PlayerTurn", "Condition$ NotPlayerTurn"),
        ("Duration$ Permanent", "Duration$ EndOfTurn"),
        ("Static$ True", "Static$ False"),
        ("ValidCard$ Land", "ValidCard$ Card"),
    ] {
        assert!(
            !forge_test_blockers(&ARCH.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}
