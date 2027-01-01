//! D-706. See docs/rules-notes/d706-private-destinations.md.
mod knowledge;
use card_model::{CardDest, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Red Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CHOOSE: &str = "Name:Test Valley Map\nManaCost:0\nTypes:Instant\n\
A:SP$ PeekAndReveal | Defined$ You | PeekAmount$ 3 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Pick | SpellDescription$ Text.\n\
SVar:Pick:DB$ ChooseCard | Defined$ You | Amount$ 1 | ChoiceTitle$ Choose a card | Choices$ Card.IsRemembered | Mandatory$ True | ChoiceZone$ Library | SubAbility$ Field\n\
SVar:Field:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | Defined$ ChosenCard | ConditionDefined$ Remembered | ConditionPresent$ Card.Land+ChosenCard | ConditionCompare$ EQ1 | Tapped$ True | Optional$ True | SubAbility$ Take\n\
SVar:Take:DB$ ChangeZone | Defined$ ChosenCard | Origin$ Library | Destination$ Hand | ConditionDefined$ Remembered | ConditionPresent$ Card.ChosenCard+inZoneBattlefield | ConditionCompare$ EQ0 | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True\nOracle:Text.";
const ONE: &str = "Name:Test Red Reef\nManaCost:0\nTypes:Creature Elemental\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self,Elemental.Other+YouCtrl | Execute$ Peek | TriggerDescription$ Text.\n\
SVar:Peek:DB$ PeekAndReveal | PeekAmount$ 1 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Field\n\
SVar:Field:DB$ ChangeZone | Optional$ True | ForgetChanged$ True | Origin$ Library | Destination$ Battlefield | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Land | ConditionCompare$ GE1 | Tapped$ True | SubAbility$ Take\n\
SVar:Take:DB$ ChangeZone | Origin$ Library | Destination$ Hand | Defined$ Remembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FILTER: &str = "Name:Test Fox Lodge\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Other:Choose\n\
SVar:Choose:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
SVar:Look:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Card.ChosenType | RevealOptional$ True | RememberRevealed$ True | SubAbility$ Take\n\
SVar:Take:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ Drop\n\
SVar:Drop:DB$ ChangeZone | Defined$ TopOfLibrary | Origin$ Library | Destination$ Graveyard | Optional$ True | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:As this artifact enters, choose a creature type. When it enters, look at the top card of your library. If it is a card of the chosen type, you may reveal it and put it into your hand. Otherwise you may put the card into your graveyard.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, CHOOSE, ONE, FILTER], &[]),
        706,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 10);
    sc
}
fn move_card(s: &mut Script, id: ObjectId, dest: CardDest) {
    s.pick(
        "destination",
        |_, o| matches!(o,OptionDesc::LibraryCard{card,to,..} if *card==id&&*to==dest),
    );
}
#[test]
fn cr_701_20e_land_entry_preserves_the_land_play_and_randomizes_only_the_remainder() {
    let mut sc = scene();
    let src = sc.card(A, Hand, "Test Valley Map");
    sc.card(A, Hand, "Island");
    let old = sc.cards(A, Library, &["Swamp", "Mountain"]);
    let top = sc.cards(A, Library, &["Test Red Fox", "Plains", "Forest"]);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        words.contains("top three cards") && words.contains("in a random order"),
        "{words}"
    );
    s.cast("Test Valley Map").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
    assert_eq!(s.options().len(), 5);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::LibraryCard{card,to:CardDest::Battlefield{..},..} if *card==top[0])));
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        move_card(g, top[1], CardDest::Battlefield { tapped: true });
        let land = g.find(A, Battlefield, "Plains").unwrap();
        assert!(g.st.object(land).tapped);
        assert!(g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        let lib = g.st.zones.list(Library, A);
        assert_eq!(&lib[2..], old);
        assert!(lib[..2].contains(&top[0]) && lib[..2].contains(&top[2]));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    let mut client = EventView::new(&start, Seat::Player(B));
    let mut model = knowledge::Model::new(&start, Seat::Player(B));
    for e in &s.events {
        let seen = client.redact(std::slice::from_ref(e));
        model.check(e, &seen);
    }
    model.check_view(&s.st, &player_view(&s.st, B));
}
#[test]
fn cr_121_5_a_nonland_and_a_declined_land_go_to_hand_privately() {
    let mut prior = None;
    for name in ["Test Red Fox", "Forest"] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Red Reef");
        let id = sc.card(A, Library, name);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Red Reef").pay().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
        assert_eq!(s.options().len(), if name == "Forest" { 2 } else { 1 });
        let spectator = seat_view(&s.st, Seat::Spectator);
        move_card(&mut s, id, CardDest::Hand);
        assert!(s.find(A, Hand, name).is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::Revealed { .. })),
            0
        );
        let seen = EventView::new(&start, Seat::Spectator).redact(&s.events);
        let now = (spectator, seen, seat_view(&s.st, Seat::Spectator));
        if let Some(old) = prior {
            assert_eq!(old, now);
        }
        prior = Some(now);
    }
}

#[test]
fn cr_607_2d_only_a_match_can_be_taken_and_declining_preserves_both_options() {
    for (ty, to) in [
        ("Fox", CardDest::Hand),
        ("Fox", CardDest::Graveyard),
        ("Fox", CardDest::Stay),
        ("Elf", CardDest::Graveyard),
        ("Elf", CardDest::Stay),
    ] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Fox Lodge");
        let fox = sc.card(A, Library, "Test Red Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Fox Lodge").pay().pass_all();
        s.pick(
            "creature type",
            |_, o| matches!(o,OptionDesc::CreatureType{name}if name.name()==ty),
        )
        .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
        assert_eq!(
            s.has(|_, o| matches!(
                o,
                OptionDesc::LibraryCard {
                    to: CardDest::Hand,
                    reveal: true,
                    ..
                }
            )),
            ty == "Fox"
        );
        move_card(&mut s, fox, to);
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..}if cards==&[fox])),
            usize::from(to == CardDest::Hand)
        );
        assert_eq!(
            s.find(A, Hand, "Test Red Fox").is_some(),
            to == CardDest::Hand
        );
        assert_eq!(
            s.find(A, Graveyard, "Test Red Fox").is_some(),
            to == CardDest::Graveyard
        );
        assert_eq!(s.st.objects.contains_key(&fox), to == CardDest::Stay);
    }
}
#[test]
fn cr_609_3_empty_and_short_libraries_never_force_a_draw() {
    for available in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Valley Map");
        let top = available.then(|| sc.card(A, Library, "Test Red Fox"));
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Map").pay().pass_all();
        if let Some(id) = top {
            move_card(&mut s, id, CardDest::Hand);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. } | Event::Drew { .. })),
            0
        );
    }
}
#[test]
fn other_visibility_or_fallback_instructions_stay_blocked() {
    for bad in [
        ONE.replace("ConditionPresent$ Land", "ConditionPresent$ Creature"),
        CHOOSE.replace("RandomOrder$ True", "RandomOrder$ False"),
        CHOOSE.replace("NoReveal$ True", "NoReveal$ False"),
        FILTER.replace("RevealOptional$ True", "RevealOptional$ False"),
        FILTER.replace("ConditionCompare$ EQ0", "ConditionCompare$ GE1"),
        FILTER.replace(
            "Optional$ True | ConditionDefined",
            "Optional$ False | ConditionDefined",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
