//! D-2463. CR 112.2, 115.1a, 400.7, 608.2b,d, 701.6 and 707.10a.
//! Invented inputs and contrasts for a single three-zone target.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const MOVE: &str = "Name:Test Wind Turn\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield,Stack,Graveyard | TgtZone$ Battlefield,Stack,Graveyard | ValidTgts$ Card.inZoneStack,Permanent.nonLand,Card.inZoneGraveyard | Destination$ Library | LibraryPositionAlternative$ -1 | DestinationAlternative$ Library | AlternativeDecider$ TargetedOwner\nOracle:Text.";
const SENTRY: &str = "Name:Test Wind Guide\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
A:AB$ GainLife | Cost$ T | LifeAmount$ 2\nOracle:Text.";
const SHY: &str =
    "Name:Test Quiet Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Hexproof\nOracle:Text.";
const SPELL: &str = "Name:Test Wind Gift\nManaCost:0\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const FOIL: &str = "Name:Test Wind Shield\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Counter target spell.";
const COPY: &str = "Name:Test Wind Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell\nOracle:Copy target instant or sorcery spell.";

fn scene(uncounterable: bool) -> Scenario {
    let mut spell = SPELL.to_owned();
    if uncounterable {
        spell=spell.replace("Oracle:","R:Event$ Counter | Layer$ CantHappen | ValidCard$ Card.Self | ValidSA$ Spell | Description$ Text.\nOracle:");
    }
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[MOVE, SENTRY, SHY, &spell, FOIL, COPY], &[]),
        2463,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &["Test Wind Gift", "Test Wind Echo", "Test Wind Turn"],
    );
    sc.cards(B, Hand, &["Test Wind Turn", "Test Wind Shield"]);
    sc
}

fn target(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}

#[test]
fn one_slot_allows_three_zones_and_excludes_abilities_lands_and_hexproof() {
    let mut sc = scene(false);
    let guide = sc.card(A, Battlefield, "Test Wind Guide");
    let quiet = sc.card(A, Battlefield, "Test Quiet Bird");
    let land = sc.card(A, Battlefield, "Forest");
    let grave = sc.card(B, Graveyard, "Forest");
    let buried = sc.card(A, Graveyard, "Test Quiet Bird");
    let mut s = Script::new(sc.build());
    let card = s.find(B, Hand, "Test Wind Turn").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ").to_lowercase();
    assert_eq!(text.matches("target").count(), 1, "{text}");
    assert!(
        text.contains("spell, nonland permanent")
            && text.contains("graveyard")
            && text.contains("bottom"),
        "{text}"
    );
    s.activate("Test Wind Guide").cast("Test Wind Gift");
    let ability = s.st.stack[0].id;
    let spell = s.st.stack[1].id;
    s.pass().cast("Test Wind Turn");
    for id in [guide, spell, grave, buried] {
        assert!(target(&s, id));
    }
    for id in [ability, quiet, land] {
        assert!(!target(&s, id));
    }
    assert_eq!(s.options().len(), 4);
    s.target_object(grave).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![1]));
    assert!(s.find(B, Graveyard, "Forest").is_none());
    assert_eq!(s.st.zones.libraries[1].len(), 7);
}

#[test]
fn owner_chooses_for_a_permanent_someone_else_controls() {
    let mut sc = scene(false);
    let guide = sc.card(B, Battlefield, "Test Wind Guide");
    sc.st.objects.get_mut(&guide).unwrap().controller = A;
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Turn").target_object(guide).pass_all();
    assert_eq!(s.who(), B);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.respond(Response::Pick(vec![1]));
        assert_eq!(game.name(game.st.zones.libraries[1][0]), "Test Wind Guide");
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn an_uncounterable_spell_can_be_moved() {
    let mut s = Script::new(scene(true).build());
    s.cast("Test Wind Gift");
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Wind Turn")
        .target_object(spell)
        .pass_all();
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.name(*s.st.zones.libraries[0].last().unwrap()),
        "Test Wind Gift"
    );
    assert_eq!(s.st.player(A).life, 20);
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn changing_to_another_eligible_zone_breaks_the_target() {
    let mut s = Script::new(scene(false).build());
    s.cast("Test Wind Gift");
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Wind Turn").target_object(spell);
    s.cast("Test Wind Shield")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Wind Gift").is_some());
    assert_eq!(s.st.zones.libraries[0].len(), 6);
}

#[test]
fn a_moved_copy_disappears_and_the_original_still_resolves() {
    let mut s = Script::new(scene(false).build());
    s.cast("Test Wind Gift");
    let original = s.st.stack[0].id;
    s.cast("Test Wind Echo").target_object(original).pass_all();
    let copy = s.st.stack[1].id;
    s.pass()
        .cast("Test Wind Turn")
        .target_object(copy)
        .pass_all();
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.st.zones.libraries[0].len(), 6);
    assert_eq!(s.st.stack[0].id, original);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 24);
}

#[test]
fn unsupported_branches_do_not_fall_back_to_a_different_object() {
    for bad in [
        MOVE.replace("Permanent.nonLand", "Permanent"),
        MOVE.replace("Card.inZoneStack", "Card.inZoneStack+Creature"),
        MOVE.replace("Card.inZoneGraveyard", "Card.inZoneGraveyard+YouCtrl"),
        MOVE.replace("TargetedOwner", "You"),
        MOVE.replace("Destination$ Library", "Destination$ Hand"),
        MOVE.replace(
            "TgtZone$ Battlefield,Stack,Graveyard",
            "TgtZone$ Battlefield,Stack",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
