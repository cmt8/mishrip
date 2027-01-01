//! D-789. Copy a public graveyard card while entering.
use card_model::{CounterKind, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Old Cavern\nManaCost:no cost\nTypes:Land Cave\n\
K:ETBReplacement:Copy:Mirror:Optional\n\
SVar:Mirror:DB$ Clone | Choices$ Land.Other | ChoiceZone$ Graveyard | IntoPlayTapped$ True | AddTypes$ Cave | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const SHAPE: &str = "Name:Test Stone Shape\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
K:ETBReplacement:Copy:Mirror:Optional\n\
SVar:Mirror:DB$ Clone | Choices$ Creature.Other | ChoiceZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Fearless Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/1\nK:etbCounter:P1P1:2\nOracle:Text.";
const RETURN: &str = "Name:Test Rise\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, SHAPE, CAT, RETURN], &[]),
        789,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Mountain");
    sc.card(B, Battlefield, "Test Fearless Cat");
    sc
}
#[test]
fn graveyards_only_and_decline_leaves_the_land_untapped() {
    let mut sc = scene();
    let own = sc.card(A, Graveyard, "Forest");
    let other = sc.card(B, Graveyard, "Island");
    sc.card(B, Graveyard, "Test Fearless Cat");
    let hand = sc.card(A, Hand, "Test Old Cavern");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hand)).join(" ");
    assert!(
        text.contains("enter tapped")
            && text.contains("land card in a graveyard")
            && text.contains("Cave"),
        "{text}"
    );
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: hand });
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: own },
            OptionDesc::Card { card: other },
            OptionDesc::Decline
        ]
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let json = harness::save_json(&s.st);
    for copy in [true, false] {
        let mut game = Script::new(harness::load_json(&json).unwrap());
        game.pick("copy choice", |_, o| {
            *o == if copy {
                OptionDesc::Card { card: other }
            } else {
                OptionDesc::Decline
            }
        });
        let id = game.find(A, Battlefield, "Test Old Cavern").unwrap();
        assert_eq!(game.st.object(id).tapped, copy);
        let c = chars(&game.st, id);
        assert_eq!(c.name, if copy { "Island" } else { "Test Old Cavern" });
        assert!(c.has_subtype("Cave"));
        assert_eq!(game.find(B, Graveyard, "Island"), Some(other));
    }
}
#[test]
fn a_returned_creature_cannot_choose_itself_and_uses_copied_entry_replacements() {
    let mut sc = scene();
    let model = sc.card(B, Graveyard, "Test Fearless Cat");
    let shape = sc.card(A, Graveyard, "Test Stone Shape");
    sc.card(A, Hand, "Test Rise");
    let mut s = Script::new(sc.build());
    s.cast("Test Rise").target_object(shape).pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: model }, OptionDesc::Decline]
    );
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let id = s.find(A, Battlefield, "Test Stone Shape").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(chars(&s.st, id).power, Some(5));
}
#[test]
fn no_graveyard_models_and_unknown_zones() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Stone Shape");
    let mut s = Script::new(sc.build());
    s.cast("Test Stone Shape").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Battlefield, "Test Stone Shape").is_some());
    for bad in [
        SHAPE.replace("Graveyard", "Hand"),
        SHAPE.replace("Creature.Other", "Instant.Other"),
        SHAPE.replace("Graveyard", "Graveyard,Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2241. Exile the specific creature card as a separate trigger.
const MASK_NAME: &str = "Test Glass Mask";
const MASK:&str="Name:Test Glass Mask
ManaCost:0
Types:Legendary Creature Fox Bird Scout
PT:5/3
K:ETBReplacement:Copy:Select:Optional
SVar:Select:DB$ Clone | Choices$ Creature.Other | ChoiceZone$ Graveyard | NewName$ Test Glass Mask | AddTypes$ Fox & Bird & Scout | SetPower$ 5 | SetToughness$ 3 | RememberCloneOrigin$ True | SubAbility$ OnCopy
SVar:OnCopy:DB$ ImmediateTrigger | RememberObjects$ RememberedCard | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | Execute$ Remove | SubAbility$ Clear
SVar:Remove:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Graveyard | Destination$ Exile
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const BREAK: &str = "Name:Test Glass Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const MODEL: &str = "Test Fearless Cat";

fn mask_scene() -> Scenario {
    assert_eq!(forge_test_blockers(MASK), Vec::<String>::new());
    let plain = SHAPE.replace(" | ChoiceZone$ Graveyard", "");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, CAT, RETURN, BREAK, &plain], &[]),
        2241,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 8);
    sc.cards(
        A,
        Hand,
        &[
            MASK_NAME,
            "Test Rise",
            "Test Glass Break",
            "Test Stone Shape",
        ],
    );
    sc
}

#[test]
fn a_graveyard_choice_creates_one_untargeted_trigger_independent_of_the_copy() {
    let mut sc = mask_scene();
    let model = sc.card(B, Graveyard, MODEL);
    let spare = sc.card(A, Graveyard, MODEL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, MASK_NAME).unwrap())).join(" ");
    assert!(
        text.contains("When you do, exile the copied card") && !text.contains("tap the copied"),
        "{text}"
    );
    s.cast(MASK_NAME).pass_all();
    assert!(s.options().contains(&OptionDesc::Card { card: spare }));
    s.pick("model", |_, o| *o == OptionDesc::Card { card: model });
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].remembered, [model]);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    let copy = s.find(A, Battlefield, MASK_NAME).unwrap();
    let c = chars(&s.st, copy);
    assert_eq!(c.name, MASK_NAME);
    assert_eq!((c.power, c.toughness), (Some(7), Some(5)));
    assert!(!c.supertypes.contains(&Supertype::Legendary));
    assert!(
        ["Cat", "Fox", "Bird", "Scout"]
            .iter()
            .all(|t| c.has_subtype(t))
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut replay] {
        game.cast("Test Glass Break").target_object(copy).pass_all();
        assert_eq!(game.find(B, Graveyard, MODEL), Some(model));
        assert!(game.find(A, Graveyard, MASK_NAME).is_some());
        game.pass_all();
        assert!(game.find(B, Exile, MODEL).is_some());
        assert_eq!(game.find(A, Graveyard, MODEL), Some(spare));
    }
    assert_eq!(&s.events[mark..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_card_that_left_and_returned_is_no_longer_the_model() {
    let mut sc = mask_scene();
    let model = sc.card(A, Graveyard, MODEL);
    let mut s = Script::new(sc.build());
    s.cast(MASK_NAME)
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let copy = s.find(A, Battlefield, MASK_NAME).unwrap();
    s.cast("Test Rise").target_object(model).pass_all();
    let risen = s.find(A, Battlefield, MODEL).unwrap();
    s.cast("Test Glass Break").target_object(risen).pass_all();
    let returned = s.find(A, Graveyard, MODEL).unwrap();
    assert_ne!(returned, model);
    s.pass_all();
    assert_eq!(s.find(A, Graveyard, MODEL), Some(returned));
    s.cast("Test Stone Shape")
        .pass_all()
        .pick("later copy", |_, o| *o == OptionDesc::Card { card: copy });
    let later = s.find(A, Battlefield, "Test Stone Shape").unwrap();
    let c = chars(&s.st, later);
    assert_eq!(c.name, MASK_NAME);
    assert_eq!((c.power, c.toughness), (Some(7), Some(5)));
    assert!(s.st.stack.is_empty());
}

#[test]
fn declining_the_graveyard_copy_neither_changes_the_original_nor_exiles_a_card() {
    let mut sc = mask_scene();
    let model = sc.card(A, Graveyard, MODEL);
    let mut s = Script::new(sc.build());
    s.cast(MASK_NAME)
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Graveyard, MODEL), Some(model));
    let mask = s.find(A, Battlefield, MASK_NAME).unwrap();
    assert!(
        chars(&s.st, mask)
            .supertypes
            .contains(&Supertype::Legendary)
    );
}

#[test]
fn graveyard_copy_trigger_requires_the_checked_origin_and_exile_sequence() {
    for bad in [
        MASK.replace("Creature.Other", "Land.Other"),
        MASK.replace(" | ChoiceZone$ Graveyard", ""),
        MASK.replace("RememberCloneOrigin$ True", "RememberCloneOrigin$ False"),
        MASK.replace("ConditionCompare$ GE1", "ConditionCompare$ GE2"),
        MASK.replace("RememberObjects$ RememberedCard", "RememberObjects$ Self"),
        MASK.replace("DelayTriggerRememberedLKI", "Self"),
        MASK.replace("Origin$ Graveyard", "Origin$ Battlefield"),
        MASK.replace("Destination$ Exile", "Destination$ Hand"),
        MASK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
