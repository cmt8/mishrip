//! D-331. Private information. See docs/rules-notes/d331-private-looks.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Hidden Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const HAND: &str = "Name:Test Study\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ RevealHand | ValidTgts$ Player | Look$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
    SVar:Draw:DB$ Draw | NumCards$ 1\nOracle:Look at target player's hand. Draw a card.";
const TOP: &str = "Name:Test Study\nManaCost:0\nTypes:Instant\n\
    A:SP$ PeekAndReveal | ValidTgts$ Player | NoReveal$ True | SpellDescription$ Text.\nOracle:Look at the top card of target player's library.";
const CHOSEN: &str = "Name:Test Study\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Other:Choose\n\
    SVar:Choose:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ Text.\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
    SVar:Look:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Creature.ChosenType | RevealOptional$ True | RememberRevealed$ True | SubAbility$ Benefit\n\
    SVar:Benefit:DB$ ChangeZone | Defined$ TopOfLibrary | Origin$ Library | Destination$ Hand | ConditionDefined$ Remembered | ConditionPresent$ Creature.ChosenType | ConditionCompare$ EQ1 | SubAbility$ End\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:As this artifact enters, choose a creature type.\\nWhen this artifact enters, look at the top card of your library. If it's a creature card of the chosen type, you may reveal it and put it into your hand.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[FOX, spell], &[]),
        331,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Zone::Hand, "Test Study");
    sc
}

#[test]
fn the_look_is_private_and_retains_the_original_card_in_place() {
    for (script, zone) in [(HAND, Zone::Hand), (TOP, Zone::Library)] {
        let mut sc = scene(script);
        let card = sc.card(B, zone, "Test Hidden Fox");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Study").target_player(B).pass_all();
        assert_eq!(s.st.object(card).zone, zone);
        assert_eq!(
            s.st.zones.libraries[B.index()],
            start.zones.libraries[B.index()]
        );
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::LibraryArranged { .. }
                    | Event::Revealed { .. }
                    | Event::SearchedLibrary { .. }
            )),
            0
        );
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            usize::from(zone == Zone::Hand)
        );
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let knows = seat == Seat::Player(A) || (seat == Seat::Player(B) && zone == Zone::Hand);
            let shown = EventView::new(&start, seat).redact(&s.events);
            let expected = if knows { card } else { HIDDEN };
            assert!(
                shown
                    .iter()
                    .any(|e| matches!(e, Event::LookedAt { player, cards }
                    if *player == A && cards.as_slice() == [expected])),
                "{seat:?} {shown:?}"
            );
            if !knows {
                assert!(
                    !shown
                        .iter()
                        .any(|e| matches!(e, Event::Identified { object, .. } if *object == card))
                );
            }
        }
    }
}

#[test]
fn the_draw_happens_even_if_the_targeted_hand_is_empty() {
    let sc = scene(HAND);
    let mut s = Script::new(sc.build());
    s.cast("Test Study").target_player(B).pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}

#[test]
fn only_the_chosen_type_can_be_taken_and_only_a_taken_card_is_revealed() {
    for (ty, take) in [("Fox", true), ("Fox", false), ("Elf", false)] {
        let mut sc = scene(CHOSEN);
        let card = sc.card(A, Zone::Library, "Test Hidden Fox");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Study").pass_all();
        s.pick(
            "type",
            |_, o| matches!(o, OptionDesc::CreatureType { name } if name.name() == ty),
        )
        .pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
        assert_eq!(s.options().len(), usize::from(ty == "Fox"));
        let mut observer = EventView::new(&start, Seat::Spectator);
        let seen = observer.redact(&s.events);
        assert!(
            !seen
                .iter()
                .any(|e| matches!(e, Event::Identified { object, .. } if *object == card))
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.respond(Response::Pick(if take { vec![0] } else { vec![] }));
        let seen = observer.redact(&s.events);
        assert_eq!(
            seen.iter()
                .any(|e| matches!(e, Event::Revealed { cards, .. } if cards.as_slice() == [card])),
            take
        );
        assert_eq!(s.find(A, Zone::Hand, "Test Hidden Fox").is_some(), take);
        if !take {
            assert_eq!(s.st.zones.libraries[A.index()].last(), Some(&card));
        }
        assert_eq!(s.count(|e| matches!(e, Event::LibraryArranged { .. })), 0);
    }
}

#[test]
fn incomplete_or_different_effects_do_not_silently_turn_into_private_looks() {
    for bad in [
        HAND.replace("Look$ True", "Look$ False"),
        HAND.replace("Player |", "Creature |"),
        TOP.replace("NoReveal$ True", "NoReveal$ True | PeekAmount$ 2"),
        CHOSEN.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        CHOSEN.replace(
            "ConditionPresent$ Creature.ChosenType",
            "ConditionPresent$ Creature",
        ),
        CHOSEN.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        CHOSEN.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Benefit",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2738. See docs/rules-notes/d2738-private-take.md.
mod taking {
    use super::*;
    use card_model::{CounterKind, ManaType};
    use engine_core::{ObjectId, zones::Zone::*};
    use harness::forge_test_blockers_with_tokens;

    const FRONT: &str = "Test Glade";
    const BACK: &str = "Test Garden";
    const BREAD: (&str, &str) = (
        "test_loaf",
        "Name:Test Loaf\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
    );
    const QUEST: &str = r#"Name:Test Glade
ManaCost:W
Types:Enchantment
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.
SVar:Look:DB$ PeekAndReveal | PeekAmount$ 1 | RevealValid$ Artifact,Creature | RevealOptional$ True | RememberRevealed$ True | SubAbility$ Keep
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ Make
SVar:Make:DB$ Token | TokenScript$ test_loaf | TokenOwner$ You | ConditionDefined$ Remembered | ConditionPresent$ Card.inZoneHand | ConditionCompare$ EQ1 | SubAbility$ Flip
SVar:Flip:DB$ SetState | Defined$ Self | Mode$ Transform | ConditionDefined$ Remembered | ConditionPresent$ Card.inZoneHand | ConditionCompare$ EQ1 | SubAbility$ Wipe
SVar:Wipe:DB$ Cleanup | ClearRemembered$ True
AlternateMode:DoubleFaced
Oracle:You may reveal a card. Create a token and transform this enchantment.

ALTERNATE

Name:Test Garden
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ W | Amount$ 1 | SpellDescription$ Text.
A:AB$ PutCounterAll | Cost$ 3 T Sac<1/Artifact> | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:Text."#;
    const LENS: &str = "Name:Test Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
    const END: &str = "Name:Test Undo\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment\nOracle:Text.";
    fn glade() -> (Scenario, ObjectId) {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[FOX, QUEST, LENS, END], &[BREAD]),
            2738,
        );
        sc.turn(B, Step::End);
        sc.library(A, "Island", 5);
        sc.library(B, "Island", 5);
        let id = sc.card(A, Battlefield, FRONT);
        (sc, id)
    }
    fn upkeep(sc: Scenario) -> Script {
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s
    }
    fn keep(s: &mut Script) {
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        s.respond(Response::Pick(vec![0]));
    }

    #[test]
    fn private_look_offers_only_matches_and_declining_keeps_the_card_hidden() {
        for top in ["Island", "Test Hidden Fox", "Test Lens"] {
            let (mut sc, id) = glade();
            let card = sc.card(A, Library, top);
            let mut s = upkeep(sc);
            let start = s.st.clone();
            s.pass_all();
            assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
            assert_eq!(s.options().len(), usize::from(top != "Island"));
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.st.zones.libraries[A.index()].last(), Some(&card));
            let events = EventView::new(&start, Seat::Player(B)).redact(&s.events);
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e,Event::Identified{object,..} if *object==card))
            );
            assert_eq!(
                s.count(|e| matches!(e, Event::Revealed { .. } | Event::Drew { .. })),
                0
            );
            assert_eq!(s.name(id), FRONT);
            assert!(s.find(A, Battlefield, "Test Loaf").is_none());
        }
    }

    #[test]
    fn taking_reveals_without_drawing_and_the_land_can_immediately_tap_or_later_spend_the_token() {
        let (mut sc, id) = glade();
        let fox = sc.card(A, Battlefield, "Test Hidden Fox");
        let other = sc.card(B, Battlefield, "Test Hidden Fox");
        sc.cards(A, Battlefield, &["Island"; 3]);
        let card = sc.card(A, Library, "Test Lens");
        let mut s = upkeep(sc);
        s.pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.respond(Response::Pick(vec![0]));
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.as_slice()==[card])),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
        assert!(s.find(A, Hand, "Test Lens").is_some());
        assert_eq!(s.name(id), BACK);
        let loaf = s.find(A, Battlefield, "Test Loaf").unwrap();
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
        let mut tap = Script::new(s.st.clone());
        tap.tap(BACK, ManaType::White);
        s.pass_all().pass_all().activate(BACK).pay();
        if s.kind() == ChoiceKind::Sacrifice {
            s.respond(Response::Pick(vec![0]));
        }
        s.pay().pass_all();
        assert!(!s.st.still_there(loaf));
        assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(s.st.object(other).counters_of(CounterKind::PlusOne), 0);
    }
    #[test]
    fn cr_903_9b_a_replacement_can_prevent_both_consequences() {
        let (mut sc, id) = glade();
        sc.commander(A, Library, "Test Hidden Fox");
        let mut s = upkeep(sc);
        keep(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.pick("redirect", |_, o| *o == OptionDesc::Accept);
        assert!(s.find(A, Command, "Test Hidden Fox").is_some());
        assert!(s.find(A, Battlefield, "Test Loaf").is_none());
        assert_eq!(s.name(id), FRONT);
    }
    #[test]
    fn the_trigger_still_gives_the_token_after_its_source_leaves() {
        let (mut sc, id) = glade();
        sc.card(A, Library, "Test Hidden Fox");
        sc.card(A, Hand, "Test Undo");
        let mut s = upkeep(sc);
        s.cast("Test Undo").target_object(id).pass_all();
        keep(&mut s);
        assert!(!s.st.still_there(id));
        assert!(s.find(A, Battlefield, "Test Loaf").is_some());
    }
    #[test]
    fn cr_701_27g_copying_the_trigger_can_give_two_tokens_but_only_one_transformation() {
        let (mut sc, id) = glade();
        sc.cards(A, Library, &["Test Hidden Fox"; 2]);
        sc.card(A, Battlefield, "Test Lens");
        let mut s = upkeep(sc);
        let trigger = s.st.stack[0].id;
        s.activate("Test Lens")
            .target_object(trigger)
            .pay()
            .pass_all();
        keep(&mut s);
        keep(&mut s);
        assert_eq!(s.name(id), BACK);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            2
        );
    }
    #[test]
    fn consume_both_checks_and_the_complete_chain() {
        let blocked = |card: &str| forge_test_blockers_with_tokens(card, &[BREAD]);
        assert!(blocked(QUEST).is_empty());
        for bad in [
            QUEST.replacen("ConditionCompare$ EQ1", "ConditionCompare$ EQ0", 1),
            QUEST.replace(
                "inZoneHand | ConditionCompare$ EQ1 | SubAbility$ Wipe",
                "inZoneExile | ConditionCompare$ EQ1 | SubAbility$ Wipe",
            ),
            QUEST.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
            QUEST.replace("Transform |", "Transform | Optional$ True |"),
            QUEST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        ] {
            assert!(!blocked(&bad).is_empty(), "{bad}");
        }
    }
}
