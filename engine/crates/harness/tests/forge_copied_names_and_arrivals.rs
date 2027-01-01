//! D-2440. CR 201.2a, 603.6c, 608.2h and 707.9a. Name-based activations and graveyard models.
use card_model::{Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK: &str = "Name:Test Copper Shell
ManaCost:0
Types:Creature Bird
PT:1/2
K:ETBReplacement:Copy:Model:Optional
SVar:Model:DB$ Clone | Choices$ Creature.Other | AddAbilities$ Shatter
SVar:Shatter:AB$ Destroy | Cost$ U B T | ValidTgts$ Creature.sameName | TgtPrompt$ Select a bird.
Oracle:Text.";
const VEIL: &str = "Name:Test Red Veil
ManaCost:0
Types:Legendary Creature Bird
PT:4/4
K:Hexproof
T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.!token+OppOwn | TriggerZones$ Battlefield | Execute$ Mirror | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Mirror:DB$ Clone | Defined$ TriggeredCardLKICopy | NewName$ Test Red Veil | AddTypes$ Legendary | AddKeywords$ Hexproof | GainThisAbility$ True | Optional$ True | AddSVars$ Mirror
Oracle:Text.";
const BIRD: &str =
    "Name:Test Green Hen\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Haste\nOracle:Haste";
const FISH: &str = "Name:Test Lake Shark\nManaCost:2\nTypes:Creature Fish\nPT:3/2\nOracle:";
const SHAPE: &str = "Name:Test Flat Stone\nManaCost:0\nTypes:Creature Fish\nPT:1/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | GainThisAbility$ True | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Copper Tide\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Copper Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Copper Spill\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Copper Wave\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    for card in [MASK, VEIL] {
        assert_eq!(forge_test_blockers(card), Vec::<String>::new(), "{card}");
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[MASK, VEIL, BIRD, FISH, SHAPE, KILL, EXILE, MILL, BOUNCE],
            &[],
        ),
        2440,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc
}
fn copied() -> (Script, ObjectId, ObjectId) {
    let mut sc = setup();
    let model = sc.card(B, Battlefield, "Test Green Hen");
    sc.cards(A, Battlefield, &["Test Lake Shark", "Island", "Swamp"]);
    sc.cards(A, Hand, &["Test Copper Shell", "Test Copper Wave"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Copper Shell").unwrap())).join(" ");
    assert!(
        text.contains("target creature with the same name"),
        "{text}"
    );
    s.cast("Test Copper Shell")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let mask = s.find(A, Battlefield, "Test Copper Shell").unwrap();
    assert_eq!(chars(&s.st, mask).name, "Test Green Hen");
    s.activate("Test Copper Shell");
    assert_eq!(s.options().len(), 2);
    for id in [mask, model] {
        assert!(s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(id)
            }));
    }
    (s, mask, model)
}

#[test]
fn same_name_includes_the_copy_itself() {
    let (mut s, mask, model) = copied();
    s.target_object(mask).pay();
    assert!(s.st.object(mask).tapped);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Copper Shell").is_some());
    assert!(s.st.still_there(model));
}

#[test]
fn departed_source_uses_the_name_it_copied() {
    let (mut s, mask, model) = copied();
    s.target_object(model)
        .pay()
        .cast("Test Copper Wave")
        .target_object(mask)
        .pass_all();
    assert!(s.find(A, Hand, "Test Copper Shell").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Graveyard, "Test Green Hen").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn recheck_the_target_current_name() {
    let mut sc = setup();
    let model = sc.card(B, Battlefield, "Test Green Hen");
    let shape = sc.card(A, Battlefield, "Test Flat Stone");
    sc.cards(A, Battlefield, &["Test Lake Shark", "Island", "Swamp"]);
    sc.card(A, Hand, "Test Copper Shell");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Shell")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    // Give a second creature that name, then remove it in response.
    s.activate("Test Flat Stone")
        .target_object(model)
        .pass_all();
    s.activate("Test Copper Shell").target_object(shape).pay();
    s.activate("Test Flat Stone")
        .target("Test Lake Shark")
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, shape).name, "Test Lake Shark");
}

fn assert_copy(s: &Script, id: ObjectId, power: i32) {
    let c = chars(&s.st, id);
    assert_eq!(c.name, "Test Red Veil");
    assert!(c.has(Keyword::Hexproof));
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert_eq!(c.power, Some(power));
}

#[test]
fn copy_the_graveyard_face_even_if_the_dead_creature_was_a_copy() {
    let mut sc = setup();
    let veil = sc.card(A, Battlefield, "Test Red Veil");
    let hen = sc.card(B, Battlefield, "Test Green Hen");
    let shape = sc.card(B, Battlefield, "Test Flat Stone");
    sc.cards(
        A,
        Hand,
        &["Test Copper Tide", "Test Copper Tide", "Test Copper Dust"],
    );
    let mut s = Script::new(sc.build());
    s.pass()
        .activate("Test Flat Stone")
        .target_object(hen)
        .pass_all();
    assert_eq!(chars(&s.st, shape).power, Some(2));
    s.cast("Test Copper Tide").target_object(shape).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let card = s.find(B, Graveyard, "Test Flat Stone").unwrap();
    s.cast("Test Copper Dust").target_object(card).pass_all();
    assert!(s.find(B, Exile, "Test Flat Stone").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all()
            .pick("copy departed card", |_, o| *o == OptionDesc::Accept);
        assert_copy(g, veil, 1);
        assert!(g.st.stack.is_empty());
        g.cast("Test Copper Tide").target_object(hen).pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all()
            .pick("retain the ability", |_, o| *o == OptionDesc::Accept);
        assert_copy(g, veil, 2);
        assert!(chars(&g.st, veil).has(Keyword::Haste));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn each_opposing_card_milled_together_has_an_independent_choice() {
    let mut sc = setup();
    let veil = sc.card(A, Battlefield, "Test Red Veil");
    for player in [A, B] {
        sc.cards(player, Library, &["Test Lake Shark", "Test Green Hen"]);
    }
    sc.cards(A, Hand, &["Test Copper Spill", "Test Copper Spill"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Spill")
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert!(s.st.stack.is_empty());
    s.cast("Test Copper Spill")
        .target_player(B)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_copy(&s, veil, 4);
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(chars(&s.st, veil).power, Some(2 | 3)));
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_departed_recipient_cannot_become_a_copy() {
    let mut sc = setup();
    let veil = sc.card(A, Battlefield, "Test Red Veil");
    let hen = sc.card(B, Battlefield, "Test Green Hen");
    sc.cards(A, Hand, &["Test Copper Tide", "Test Copper Wave"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Tide").target_object(hen).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Copper Wave")
        .target_object(veil)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Red Veil").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn the_grant_and_graveyard_model_must_be_bound() {
    for bad in [
        MASK.replace("Creature.sameName", "Creature.sameName+Other"),
        MASK.replace("Cost$ U B T", "Cost$ U B T | TargetMax$ 2"),
        VEIL.replace("AddSVars$ Mirror", "AddSVars$ Unknown"),
        VEIL.replace("Creature.!token+OppOwn", "Card.!token+OppOwn"),
        VEIL.replace("GainThisAbility$ True", "GainThisAbility$ False"),
        VEIL.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        VEIL.replace("Origin$ Any", "Origin$ Battlefield"),
        VEIL.replace("NewName$ Test Red Veil", "NewName$ Test Green Hen"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_grant_itself_is_copiable_and_requires_accepting_the_entry_copy() {
    for accept in [false, true] {
        let mut sc = setup();
        let model = sc.card(B, Battlefield, "Test Green Hen");
        let shape = sc.card(A, Battlefield, "Test Flat Stone");
        sc.card(A, Hand, "Test Copper Shell");
        let mut s = Script::new(sc.build());
        let choice = if accept {
            OptionDesc::Card { card: model }
        } else {
            OptionDesc::Decline
        };
        s.cast("Test Copper Shell")
            .pass_all()
            .pick("enter", |_, o| *o == choice);
        let mask = s.find(A, Battlefield, "Test Copper Shell").unwrap();
        s.activate("Test Flat Stone").target_object(mask).pass_all();
        let activations = |id| {
            chars(&s.st, id)
                .abilities
                .iter()
                .filter(|a| {
                    matches!(
                        s.st.catalog.ability(**a),
                        card_model::AbilityDef::Activated { .. }
                    )
                })
                .count()
        };
        assert_eq!(activations(mask), usize::from(accept));
        // The shape retains its own activation in addition to the grant.
        assert_eq!(activations(shape), usize::from(accept) + 1);
    }
}
