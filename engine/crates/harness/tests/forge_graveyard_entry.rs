//! D-444. Invented scripts. See docs/rules-notes/d444-graveyard-entry.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPIRIT: &str = "Name:Test River Spirit\nManaCost:1 U\nTypes:Creature Spirit\nPT:1/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Graveyard | OptionalDecider$ You | Execute$ Awaken | TriggerDescription$ Text.\n\
 SVar:Awaken:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2\n\
 Oracle:Whenever a land you control enters, you may return this card from your graveyard to the battlefield.\\nWhenever a land you control enters, you gain 2 life.";
const TOME: &str = "Name:Test River Tome\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Island.YouCtrl | TriggerZones$ Graveyard | Execute$ Recover | TriggerDescription$ Text.\n\
 SVar:Recover:AB$ ChangeZone | Cost$ U | Origin$ Graveyard | Destination$ Hand | Defined$ Self\n\
 Oracle:Whenever an Island you control enters, you may pay {U}. If you do, return this card from your graveyard to your hand.";
const SHOAL: &str = "Name:Test River Shoal\nManaCost:no cost\nTypes:Land Island\nOracle:Text.";
const DOUBLER: &str = "Name:Test River Echo\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Land | Destination$ Battlefield | Description$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test River Land\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test River Ruin\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPIRIT, TOME, SHOAL, DOUBLER, LAND, REMOVE], &[]),
        444,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    let island = sc.card(A, Hand, "Island");
    (sc, island)
}
fn play(s: &mut Script, id: ObjectId) {
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: id });
}

#[test]
fn only_the_owners_graveyard_copy_triggers_and_the_owner_may_decline() {
    for accept in [true, false] {
        let (mut sc, island) = setup();
        let src = sc.card(A, Graveyard, "Test River Spirit");
        sc.card(B, Graveyard, "Test River Spirit");
        sc.card(A, Exile, "Test River Spirit");
        sc.card(A, Hand, "Test River Spirit");
        sc.card(A, Battlefield, "Test River Echo");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("you may return this card from your graveyard to the battlefield"),
            "{text}"
        );
        play(&mut s, island);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==src)),
            1
        );
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        assert!(player_view(&s.st, B).decision.is_none());
        let before = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("decide", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(
                g.find(A, Battlefield, "Test River Spirit").is_some(),
                accept
            );
            assert_eq!(g.find(A, Graveyard, "Test River Spirit").is_some(), !accept);
            assert!(g.find(B, Graveyard, "Test River Spirit").is_some());
            assert_eq!(g.st.player(A).life, 40);
        }
        assert_eq!(&s.events[before..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn battlefield_abilities_and_graveyard_abilities_do_not_overlap() {
    let (mut sc, island) = setup();
    sc.card(A, Battlefield, "Test River Spirit");
    let mut s = Script::new(sc.build());
    play(&mut s, island);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn a_card_returned_and_destroyed_again_is_a_new_graveyard_object() {
    let (mut sc, island) = setup();
    let old = sc.card(A, Graveyard, "Test River Spirit");
    sc.card(A, Hand, "Test River Land");
    sc.card(A, Hand, "Test River Ruin");
    let forest = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    play(&mut s, island);
    s.cast("Test River Land")
        .pay()
        .pass_all()
        .pick("land", |_, o| *o == OptionDesc::Card { card: forest });
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pick("return", |_, o| *o == OptionDesc::Accept);
    s.cast("Test River Ruin")
        .target("Test River Spirit")
        .pay()
        .pass_all();
    let new = s.find(A, Graveyard, "Test River Spirit").unwrap();
    assert_ne!(old, new);
    s.pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("return", |_, o| *o == OptionDesc::Accept);
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Graveyard, "Test River Spirit"), Some(new));
}

#[test]
fn a_subtype_watch_charges_mana_at_resolution_before_returning_to_hand() {
    for pay in [true, false] {
        let (mut sc, island) = setup();
        let id = sc.card(A, Graveyard, "Test River Tome");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("return this card from your graveyard to your hand"),
            "{text}"
        );
        play(&mut s, island);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("choose", |_, o| {
            *o == if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        assert_eq!(s.find(A, Hand, "Test River Tome").is_some(), pay);
        assert_eq!(s.find(A, Graveyard, "Test River Tome").is_some(), !pay);
        assert_eq!(
            s.st.object(s.find(A, Battlefield, "Island").unwrap())
                .tapped,
            pay
        );
    }
    let (mut sc, _) = setup();
    sc.card(A, Graveyard, "Test River Tome");
    let land = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    play(&mut s, land);
    assert!(s.st.stack.is_empty());
}

#[test]
fn no_unbound_objects_merged_triggers_or_unconfirmed_optional_actions() {
    for bad in [
        SPIRIT.replace("TriggerZones$ Graveyard", "TriggerZones$ Exile"),
        SPIRIT.replace(
            "Origin$ Graveyard",
            "Defined$ TriggeredCard | Origin$ Graveyard",
        ),
        SPIRIT.replace("Origin$ Graveyard", "Origin$ Exile"),
        SPIRIT.replace("you may return", "return"),
        SPIRIT.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        SPIRIT.replace("Execute$ Awaken", "Secondary$ True | Execute$ Awaken"),
        SPIRIT.replace("Origin$ Graveyard", "SubAbility$ Heal | Origin$ Graveyard"),
        TOME.replace("Island.YouCtrl", "Land.YouCtrl")
            .replace("Cost$ U", "Cost$ Sac<1/CARDNAME>"),
        TOME.replace("Island.YouCtrl", "Land.YouCtrl")
            .replace("Defined$ Self", "ValidTgts$ Card.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

// D-661. Choose one legal target in the graveyard before choosing its destination.
const WARDEN: &str = "Name:Test Shore Warden\nManaCost:1\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Bring | TriggerDescription$ Text.\n\
SVar:Bring:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | DestinationAlternative$ Battlefield | DestAltSVar$ TriggeredCard$Valid Plains | ValidTgts$ Permanent.YouOwn+nonLand\n\
Oracle:Whenever a land you control enters, you may return target nonland permanent card from your graveyard to your hand. If that land is a Plains, you may return that card to the battlefield instead.";
const COAST: &str = "Name:Test Marble Shore\nManaCost:no cost\nTypes:Land Plains Island\nOracle:";
const RIP: &str = "Name:Test Shore Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Shore Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn return_trigger(land: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WARDEN, COAST, RIP, DUST], &[]),
        661,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let src = sc.card(A, Battlefield, "Test Shore Warden");
    let id = sc.card(A, Hand, land);
    let target = sc.card(A, Graveyard, "Test Shore Warden");
    sc.card(B, Graveyard, "Test Shore Warden");
    sc.card(A, Graveyard, "Forest");
    sc.card(A, Graveyard, "Test Shore Storm");
    sc.cards(A, Hand, &["Test Shore Storm", "Test Shore Dust"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("Plains") && text.contains("battlefield instead"),
        "{text}"
    );
    play(&mut s, id);
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::Target { .. }))
            .count(),
        1
    );
    s.target_object(target);
    let entry = s.find(A, Battlefield, land).unwrap();
    (s, entry, target)
}
#[test]
fn a_plains_may_return_the_card_to_either_place_with_last_known_type() {
    for (land, destroy, field) in [
        ("Test Marble Shore", false, true),
        ("Plains", true, true),
        ("Plains", false, false),
        ("Island", false, false),
    ] {
        let (mut s, id, _) = return_trigger(land);
        if destroy {
            s.cast("Test Shore Storm").target_object(id).pass_all();
        }
        s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
        if land != "Island" {
            assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick(
                "destination",
                |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==u8::from(field)),
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, "Test Shore Warden").is_some(), !field);
        assert!(s.find(A, Graveyard, "Test Shore Warden").is_none());
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.name(**id) == "Test Shore Warden")
                .count(),
            1 + usize::from(field)
        );
    }
}
#[test]
fn a_decline_or_missing_target_never_asks_for_a_destination() {
    for remove in [false, true] {
        let (mut s, _, id) = return_trigger("Plains");
        if remove {
            s.cast("Test Shore Dust").target_object(id).pass_all();
        }
        s.pass_all();
        if !remove {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(
            s.find(
                A,
                if remove { Exile } else { Graveyard },
                "Test Shore Warden"
            )
            .is_some()
        );
    }
    for invalid in [
        WARDEN.replace(
            "TriggeredCard$Valid Plains",
            "TriggeredCard$Valid Card.tapped",
        ),
        WARDEN.replace(
            "DestinationAlternative$ Battlefield",
            "DestinationAlternative$ Library",
        ),
        WARDEN.replace("Permanent.YouOwn+nonLand", "Card"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
