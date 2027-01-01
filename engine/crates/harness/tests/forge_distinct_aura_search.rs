//! D-1127. The first Aura is cast and the searched Aura is put onto a specific host.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Banner Artist";
const ARTIST:&str="Name:Test Banner Artist
ManaCost:1
Types:Creature Human
PT:2/3
K:Shroud
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Aura.YouCtrl+wasCastByYou | TriggerZones$ Battlefield | Execute$ Take | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Take:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Aura.CanEnchantSource+cmcLEX+doesNotShareNameWith Aura.YouCtrl | ChangeNum$ 1 | ShuffleNonMandatory$ True | AttachedTo$ Self
SVar:X:TriggeredCard$CardManaCost
Oracle:You may search your library for an Aura card, put it onto the battlefield attached to this creature, then shuffle.";
const THREAD: &str =
    "Name:Test Thread\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Cloth\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const TAPE: &str =
    "Name:Test Tape\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const FLAG: &str =
    "Name:Test Flag\nManaCost:3\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const SOIL: &str =
    "Name:Test Soil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Land\nOracle:Text.";
const EEL: &str = "Name:Test Eel\nManaCost:1\nTypes:Creature Fish\nPT:2/2\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(kw: &str) -> Scenario {
    let artist = ARTIST.replace("K:Shroud", kw);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&artist, THREAD, CLOTH, TAPE, FLAG, SOIL, EEL, LIFT], &[]),
        1127,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest", "Forest"]);
    let eel = sc.card(B, Battlefield, "Test Eel");
    let tape = sc.card(A, Battlefield, "Test Tape");
    let cloth = sc.card(B, Battlefield, "Test Cloth");
    sc.attach(tape, eel);
    sc.attach(cloth, eel);
    sc.cards(A, Hand, &["Test Thread", "Test Lift"]);
    sc.cards(
        A,
        Library,
        &[
            "Test Thread",
            "Test Cloth",
            "Test Tape",
            "Test Flag",
            "Test Soil",
            "Test Eel",
        ],
    );
    sc
}
fn start(kw: &str) -> Script {
    let mut s = Script::new(setup(kw).build());
    s.cast("Test Thread").target("Test Eel").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn search(s: &mut Script, yes: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("search", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        usize::from(yes)
    );
    if yes {
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    }
}
#[test]
fn a_cast_aura_allows_a_private_search_then_untargeted_attachment_without_triggering_again() {
    let mut s = start("K:Shroud");
    let host = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("if you cast it")
            && text.contains("different name")
            && text.contains("attached to this"),
        "{text}"
    );
    search(&mut s, true);
    let cloth = s.find(A, Library, "Test Cloth").unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: cloth }]);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.respond(Response::Pick(vec![0]));
        let new = g.find(A, Battlefield, "Test Cloth").unwrap();
        assert_eq!(g.st.object(new).attached_to, Some(host));
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn departing_aura_keeps_mana_value_but_no_longer_restricts_the_name() {
    let mut s = start("K:Shroud");
    s.cast("Test Lift").target("Test Thread").pay().pass_all();
    search(&mut s, true);
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Thread")));
    assert!(s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Cloth")));
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn no_other_host_when_protected_or_gone_but_can_still_search() {
    for bounce in [false, true] {
        let mut s = start(if bounce {
            ""
        } else {
            "K:Protection:Enchantment:enchantments"
        });
        if bounce {
            s.cast("Test Lift").target(NAME).pay().pass_all();
        }
        search(&mut s, true);
        assert!(s.options().is_empty());
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert!(s.find(A, Library, "Test Cloth").is_some());
    }
}
#[test]
fn decline_means_no_shuffle() {
    let mut s = start("K:Shroud");
    search(&mut s, false);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_another_host_or_comparison_without_a_matching_entrant() {
    for bad in [
        ARTIST.replace("AttachedTo$ Self", "AttachedTo$ TriggeredCard"),
        ARTIST.replace("cmcLEX", "cmcLTX"),
        ARTIST.replace("TriggeredCard$CardManaCost", "Count$CardManaCost"),
        ARTIST.replace("Aura.YouCtrl+wasCastByYou", "Card.Self"),
        ARTIST.replace("ChangeNum$ 1", "ChangeNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
