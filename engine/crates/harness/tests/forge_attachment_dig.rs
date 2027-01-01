//! D-1048. A private look followed by an untargeted attachment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Linen Stall";
const STALL:&str="Name:Test Linen Stall
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Look | TriggerDescription$ Text.
SVar:Look:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Aura,Equipment | DestinationZone$ Battlefield | DestinationZone2$ Library | LibraryPosition$ -1 | RestRandomOrder$ True | RememberChanged$ True | SubAbility$ Wearer
SVar:Wearer:DB$ ChooseCard | Choices$ Creature.YouCtrl | ChoiceTitle$ Pick a host | Amount$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Equipment | ConditionCompare$ GE1 | SubAbility$ Wear
SVar:Wear:DB$ Attach | Object$ Remembered | Defined$ ChosenCard | ConditionDefined$ Remembered | ConditionPresent$ Equipment | ConditionCompare$ GE1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
Oracle:When this enters, look at the top three cards of your library. You may put one Aura or Equipment onto the battlefield. If Equipment enters, you may attach it to a creature you control. Put the rest on the bottom in random order.";
const BOOT: &str =
    "Name:Test Linen Boot\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Linen Cloth\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const FOX: &str =
    "Name:Test Linen Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Text.";
const HAWK: &str = "Name:Test Linen Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Protection:Artifact:artifacts\nK:Protection:Enchantment:enchantments\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[STALL, BOOT, CLOTH, FOX, HAWK], &[]),
        1048,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}

fn open(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("you may attach") && words.contains("random order"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    s
}

#[test]
fn entry_precedes_the_optional_untargeted_attachment_which_precedes_the_random_bottom() {
    for attach in [true, false] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, "Test Linen Fox");
        sc.card(A, Battlefield, "Test Linen Hawk");
        sc.card(B, Battlefield, "Test Linen Fox");
        let old = sc.card(A, Battlefield, "Test Linen Boot");
        let looking = sc.cards(
            A,
            Library,
            &["Test Linen Cloth", "Plains", "Test Linen Boot"],
        );
        let mut s = open(sc);
        assert_eq!(s.options().len(), 2);
        let i = s
            .options()
            .iter()
            .position(|x| *x == OptionDesc::Card { card: looking[2] })
            .unwrap();
        s.respond(Response::Pick(vec![i]));
        assert_eq!(s.kind(), ChoiceKind::ChooseEquipmentHost);
        assert_eq!(s.options(), [OptionDesc::Card { card: host }]);
        let boot = *s
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| id != old && s.name(id) == "Test Linen Boot")
            .unwrap();
        assert_eq!(s.st.object(boot).attached_to, None);
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&looking[1]));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(if attach { vec![0] } else { vec![] }));
            assert_eq!(g.st.object(boot).attached_to, attach.then_some(host));
            assert_eq!(g.st.object(old).attached_to, None);
            let deck = g.st.zones.list(Library, A);
            assert_eq!(deck.len(), 10);
            assert!(deck[..2].iter().all(|id| looking[..2].contains(id)));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn aura_can_enchant_an_opponents_shrouded_creature_but_never_a_protected_one() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Linen Hawk");
    sc.card(A, Battlefield, "Test Linen Fox");
    let theirs = sc.card(B, Battlefield, "Test Linen Fox");
    sc.card(A, Library, "Test Linen Cloth");
    let mut s = open(sc);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.options().len(), 2);
    let i = s
        .options()
        .iter()
        .position(|x| *x == OptionDesc::Card { card: theirs })
        .unwrap();
    s.respond(Response::Pick(vec![i]));
    let aura = s.find(A, Battlefield, "Test Linen Cloth").unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(theirs));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn an_aura_without_a_host_is_not_offered_and_does_not_expose_the_private_look() {
    let mut views = Vec::new();
    for name in ["Test Linen Cloth", "Test Linen Boot"] {
        let mut sc = scene();
        let ids = sc.cards(A, Library, &["Plains", "Island", name]);
        let mut s = open(sc);
        assert_eq!(s.options().len(), usize::from(name == "Test Linen Boot"));
        views.push(player_view(&s.st, B));
        s.respond(Response::Pick(vec![]));
        assert!(
            s.st.zones.list(Library, A)[..3]
                .iter()
                .all(|id| ids.contains(id))
        );
        assert_eq!(s.st.zones.battlefield.len(), 1);
    }
    assert_eq!(views[0], views[1]);
}

#[test]
fn no_attachment_when_the_only_creature_is_an_opponents() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Linen Fox");
    sc.card(A, Library, "Test Linen Boot");
    let mut s = open(sc);
    s.respond(Response::Pick(vec![0]));
    let boot = s.find(A, Battlefield, "Test Linen Boot").unwrap();
    assert_eq!(s.st.object(boot).attached_to, None);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn incomplete_and_different_chains_stay_blocked() {
    for card in [
        STALL.replace("Creature.YouCtrl", "Creature"),
        STALL.replace("Amount$ 1", "Amount$ 1 | Mandatory$ True"),
        STALL.replace(
            "Remembered | Defined$ ChosenCard",
            "Self | Defined$ ChosenCard",
        ),
        STALL.replacen("ConditionPresent$ Equipment", "ConditionPresent$ Aura", 1),
        STALL.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        STALL.replace("you may attach", "attach"),
        STALL.replace("DigNum$ 3", "DigNum$ X"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
