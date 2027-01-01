//! D-881. Cast triggers that add abilities to the actual spell.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Test Glacier Fox";
const GUIDE: &str = "Test Snow Guide";
const PRICE: &str = "Name:Test Snow Guide\nManaCost:2 W\nTypes:Creature Scout\nPT:2/2\n\
 S:Mode$ Continuous | Affected$ Creature.Fox+YouOwn | MayPlay$ True | Condition$ PlayerTurn | MayPlayLimit$ 1 | AffectedZone$ Graveyard | EffectZone$ Battlefield | Description$ Text.\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Fox.wasCastFromYourGraveyard | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ Animate | Triggers$ Leave | Duration$ Permanent | Defined$ TriggeredCardLKICopy\n\
 SVar:Leave:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Remove | TriggerDescription$ Text.\n\
 SVar:Remove:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredNewCardLKICopy\nOracle:Whenever you cast a Fox creature spell from your graveyard, it gains \"When this creature dies, exile it.\"";
const EMBLEM: &str = "Name:Test Snow Rush\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Effect | Name$ Emblem — Test Snow | Triggers$ Cast | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Cast:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Fox | Execute$ Swift | TriggerDescription$ Text.\n\
 SVar:Swift:DB$ Animate | Keywords$ Haste | Defined$ TriggeredCardLKICopy | SubAbility$ More\n\
 SVar:More:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:You get an emblem with \"Whenever you cast a Fox spell, it gains haste until end of turn and you draw a card.\"";
const CREATURE: &str = "Name:Test Glacier Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SONG: &str = "Name:Test Fox Banner\nManaCost:0\nTypes:Kindred Artifact Fox\nOracle:";
const KILL: &str = "Name:Test Glacier Melt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Cold Snap\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Snow Drift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Snowfall\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Card.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[PRICE, EMBLEM, CREATURE, SONG, KILL, COUNTER, RETURN, OTHER],
            &[],
        ),
        881,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn removing_the_source_while_the_trigger_waits_does_not_stop_the_grant() {
    for rescue in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, GUIDE);
        sc.card(A, Graveyard, FOX);
        sc.cards(
            A,
            Hand,
            &["Test Glacier Melt", "Test Glacier Melt", "Test Snow Drift"],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, GUIDE).unwrap())).join(" ");
        assert!(
            text.contains("Whenever you cast a Fox creature spell from your graveyard")
                && text.contains("exile"),
            "{text}"
        );
        s.pick("graveyard", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
        assert_eq!(s.st.stack.len(), 2);
        s.cast("Test Glacier Melt")
            .target(GUIDE)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert!(s.find(A, Battlefield, FOX).is_some());
        s.cast("Test Glacier Melt").target(FOX).pass_all();
        assert!(s.find(A, Graveyard, FOX).is_some());
        assert_eq!(s.st.stack.len(), 1);
        if rescue {
            s.cast("Test Snow Drift").target(FOX).pass_all();
        }
        s.pass_all();
        assert!(s.find(A, if rescue { Hand } else { Exile }, FOX).is_some());
    }
}
#[test]
fn any_permission_works_but_hand_casts_and_noncreatures_skip_the_grant() {
    for (name, origin, trigger) in [
        (FOX, Graveyard, true),
        (FOX, Hand, false),
        ("Test Fox Banner", Graveyard, false),
    ] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &[GUIDE, "Test Snowfall"]);
        sc.card(A, origin, name);
        let mut s = Script::new(sc.build());
        s.cast(name);
        assert_eq!(s.st.stack.len(), if trigger { 2 } else { 1 });
    }
}
#[test]
fn the_emblem_grants_haste_until_cleanup_and_draws_even_if_the_spell_left() {
    for counter in [false, true] {
        let mut sc = scene();
        sc.cards(A, Hand, &["Test Snow Rush", FOX]);
        sc.card(B, Hand, "Test Cold Snap");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Snow Rush").unwrap())).join(" ");
        assert!(
            text.contains("haste until end of turn") && text.contains("draw a card"),
            "{text}"
        );
        s.cast("Test Snow Rush").pass_all().cast(FOX);
        assert_eq!(s.st.stack.len(), 2);
        let spell = s.st.stack[0].id;
        assert!(!chars(&s.st, spell).has(Keyword::Haste));
        if counter {
            s.pass().cast("Test Cold Snap").target(FOX).pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
        if counter {
            assert!(s.find(A, Graveyard, FOX).is_some());
            continue;
        }
        assert!(chars(&s.st, spell).has(Keyword::Haste));
        s.pass_all();
        let id = s.find(A, Battlefield, FOX).unwrap();
        assert!(chars(&s.st, id).has(Keyword::Haste));
        for _ in 0..40 {
            if s.st.turn.active == B {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                _ => s.respond(Response::Pick(vec![])),
            };
        }
        assert_eq!(s.st.turn.active, B);
        assert!(!chars(&s.st, id).has(Keyword::Haste));
    }
}
#[test]
fn reject_unverified_types_casters_and_other_animations() {
    for (old, new) in [
        ("Fox.wasCast", "Cat.wasCast"),
        ("Fox.wasCast", "Bogus.wasCast"),
        ("Fox creature spell", "Fox spell"),
        ("TriggeredCardLKICopy", "TriggeredFake"),
        ("Duration$ Permanent", "Duration$ UntilHostLeavesPlay"),
        (
            "Triggers$ Leave",
            "Triggers$ Leave | Power$ 3 | Toughness$ 3",
        ),
        ("Triggers$ Leave", "Triggers$ Leave | Keywords$ Haste"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(
            !forge_test_blockers(&PRICE.replace(old, new)).is_empty(),
            "{old} -> {new}"
        );
    }
}
