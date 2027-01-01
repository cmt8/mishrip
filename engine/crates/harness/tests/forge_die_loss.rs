//! D-1196. Signed die tables and a delayed owner loss.
//! See docs/rules-notes/d1196-subtract-and-reanimate.md. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TABLE: &str = "Name:Test Tumbler\nManaCost:1\nTypes:Artifact\n\
    A:AB$ RollDice | Cost$ T | Sides$ 3 | Modifier$ Offset | ResultSubAbilities$ Else:Drop,1:Find,2:Pull,3:Raise | SpellDescription$ Text.\n\
    SVar:Offset:Count$ValidHand Card.YouOwn/Negative\n\
    SVar:Drop:DB$ Discard | Mode$ Hand\n\
    SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Hidden$ True | ChangeNum$ 1 | ChangeType$ Card.YouCtrl | AtRandom$ True\n\
    SVar:Pull:DB$ Draw | NumCards$ 1\n\
    SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | Mandatory$ True | GainControl$ True | ChangeType$ Creature | RememberChanged$ True | SubAbility$ Mark\n\
    SVar:Mark:DB$ Effect | RememberObjects$ RememberedCard | Duration$ Permanent | Triggers$ Ends,Death | SubAbility$ Clear\n\
    SVar:Ends:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ExcludedDestinations$ Graveyard | ValidCard$ Card.IsRemembered | Static$ True | Execute$ Stop\n\
    SVar:Death:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.IsRemembered | Execute$ Loss\n\
    SVar:Loss:DB$ LosesGame | Defined$ RememberedOwner | SubAbility$ Stop\n\
    SVar:Stop:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\n\
    Oracle:Return a card at random from your graveyard to your hand. Put a creature card from any graveyard onto the battlefield under your control. When that creature dies, its owner loses the game.";
const MOTH: &str = "Name:Test Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Mallet\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Destroy | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Ashpot\nManaCost:1\nTypes:Artifact\n\
    A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | TgtZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Exit\nManaCost:1\nTypes:Artifact\n\
    A:AB$ ChangeZone | Cost$ T | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup(table: &str, seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[table, MOTH, KILL, ASH, EXILE], &[]),
        seed,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Zone::Battlefield,
        &["Test Tumbler", "Test Mallet", "Test Ashpot", "Test Exit"],
    );
    sc
}

#[test]
fn a_signed_offset_leaves_the_natural_face_intact() {
    let mut seen = [false; 3];
    for seed in 0..64 {
        let mut sc = setup(TABLE, seed);
        sc.card(A, Zone::Hand, "Swamp");
        sc.card(A, Zone::Graveyard, "Island");
        sc.card(B, Zone::Graveyard, "Test Moth");
        let mut s = Script::new(sc.build());
        s.activate("Test Tumbler").pass_all();
        let face = s
            .events
            .iter()
            .find_map(|e| match e {
                Event::DiceRolled {
                    player: A,
                    sides: 3,
                    natural,
                    modifier: -1,
                } => Some(natural[0]),
                _ => None,
            })
            .unwrap();
        seen[(face - 1) as usize] = true;
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Zone::Graveyard, "Swamp").is_some(), face == 1);
        assert_eq!(s.find(A, Zone::Hand, "Island").is_some(), face == 2);
        assert_eq!(s.find(A, Zone::Hand, "Forest").is_some(), face == 3);
        assert!(s.find(B, Zone::Graveyard, "Test Moth").is_some());
        assert!(s.st.delayed.is_empty());
        if seen == [true; 3] {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

fn one() -> String {
    TABLE
        .replace("Sides$ 3", "Sides$ 1")
        .replace("1:Find,2:Pull,3:Raise", "1:Raise")
        .lines()
        .filter(|l| !l.starts_with("SVar:Find:") && !l.starts_with("SVar:Pull:"))
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn negative_is_a_fallback_and_missing_creatures_leave_no_watch() {
    for hand in [false, true] {
        let mut sc = setup(&one(), 1196);
        if hand {
            sc.cards(A, Zone::Hand, &["Swamp", "Island"]);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Tumbler").pass_all().keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Zone::Graveyard, "Island").is_some(), hand);
        assert_eq!(s.find(A, Zone::Graveyard, "Swamp").is_some(), hand);
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn only_death_of_the_returned_permanent_loses_its_owner_the_game() {
    for die in [false, true] {
        let mut sc = setup(&one(), 1197);
        let mine = sc.card(A, Zone::Graveyard, "Test Moth");
        let theirs = sc.card(B, Zone::Graveyard, "Test Moth");
        sc.card(C, Zone::Graveyard, "Forest");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Zone::Battlefield, "Test Tumbler").unwrap();
        let text = &rules_text(s.st.card_def(source))[0];
        assert!(
            text.contains("If the result is 0 or less, discard your hand."),
            "{text}"
        );
        assert!(
            text.contains(". When that creature dies, its owner loses the game."),
            "{text}"
        );
        assert!(
            text.contains("subtract the number of cards in your hand"),
            "{text}"
        );
        s.activate("Test Tumbler").pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
        assert_eq!(s.options().len(), 2);
        assert!(s.options().contains(&OptionDesc::Card { card: mine }));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("opponent's creature", |_, o| {
            *o == OptionDesc::Card { card: theirs }
        });
        let returned = s.find(B, Zone::Battlefield, "Test Moth").unwrap();
        assert_ne!(returned, theirs);
        assert_eq!(s.st.object(returned).controller, A);
        assert_eq!(s.st.delayed.len(), 1);
        s.st = load_json(&save_json(&s.st)).unwrap();
        if die {
            s.activate("Test Exit").target_object(source).pass_all();
            s.activate("Test Mallet").target_object(returned).pass_all();
            assert_eq!(s.st.stack.len(), 1);
            assert!(s.st.in_game(B));
            let moved = s.find(B, Zone::Graveyard, "Test Moth").unwrap();
            s.activate("Test Ashpot").target_object(moved).pass_all();
            assert!(s.find(B, Zone::Exile, "Test Moth").is_some());
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
        } else {
            s.activate("Test Exit").target_object(returned).pass_all();
            assert!(s.find(B, Zone::Exile, "Test Moth").is_some());
        }
        assert_eq!(s.st.in_game(B), !die);
        assert!(s.st.in_game(A) && s.st.in_game(C));
        assert!(s.st.delayed.is_empty());
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn reject_ambiguous_subtraction_watch_or_loser() {
    for bad in [
        TABLE.replace("Card.YouOwn/Negative", "Card.YouOwn/Minus.1"),
        TABLE.replace("Else:Drop,", "4:Drop,"),
        TABLE.replace("1:Find", "0:Find"),
        TABLE.replace("Sides$ 3", "Sides$ 3 | Amount$ 2"),
        TABLE.replace("RememberedOwner", "RememberedController"),
        TABLE.replace(
            "ExcludedDestinations$ Graveyard",
            "ExcludedDestinations$ Hand",
        ),
        TABLE.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        TABLE.replace("Mandatory$ True", "Mandatory$ False"),
        TABLE.replace("Static$ True", "Static$ True | Other$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
