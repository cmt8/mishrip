//! D-430. See docs/rules-notes/d430-divide-three.md.
use card_model::{ThreeDestinations, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Sift";
const CAT: &str = "Name:Test Lynx\nManaCost:0\nTypes:Creature Cat\nPT:2/1\nOracle:";
const OWL: &str = "Name:Test Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const LOOK:&str="Name:Test Sift
ManaCost:0
Types:Sorcery
A:SP$ Dig | DigNum$ 3 | ChangeNum$ 1 | LibraryPosition2$ 0 | SkipReorder$ True | SubAbility$ Middle | SpellDescription$ Text.
SVar:Middle:DB$ Dig | DigNum$ 2 | ChangeNum$ 1 | DestinationZone$ ";
const EXILE:&str="Library | LibraryPosition2$ 0 | NoReveal$ True | SubAbility$ Tail
SVar:Tail:DB$ Dig | DigNum$ 1 | ChangeNum$ All | NoReveal$ True | DestinationZone$ Exile | SkipReorder$ True | RememberChanged$ True | SubAbility$ Permit | NoLooking$ True
SVar:Permit:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Play | SubAbility$ End | ForgetOnMoved$ Exile
SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.
SVar:End:DB$ Cleanup | ClearRemembered$ True";
const FIND:&str="Name:Test Hungry Root
ManaCost:0
Types:Creature Plant
PT:0/0
K:Ward:3
K:Devour:3:Land
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Dig | TriggerDescription$ Text.
SVar:Dig:DB$ Dig | DigNum$ X | ChangeNum$ Any | ChangeValid$ Land | DestinationZone$ Battlefield | Tapped$ True | SkipReorder$ True | SubAbility$ Mix
SVar:Mix:DB$ Shuffle | Defined$ You
SVar:X:Count$CardPower
Oracle:Text.";
fn split(dest: &str) -> String {
    format!("{LOOK}{dest}\nOracle:Text.")
}
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, CAT, OWL], &[]),
        430,
    );
    sc.library(B, "Forest", 10);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn play(dest: &str, library: &[&str]) -> Script {
    let mut sc = scene(&split(dest));
    sc.cards(A, Library, library);
    sc.card(A, Hand, SPELL);
    let mut s = Script::new(sc.build());
    s.cast(SPELL).pay().pass_all();
    s
}
#[test]
fn cr_701_20e_single_private_choice_assigns_three_distinct_cards() {
    let mut s = play(EXILE, &["Test Owl", "Forest", "Test Lynx", "Forest"]);
    assert_eq!(
        s.kind(),
        ChoiceKind::DivideThree(ThreeDestinations::HandBottomExile)
    );
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAtLibrary { count: 3, .. })),
        1
    );
    for who in [Seat::Player(B), Seat::Spectator] {
        assert!(
            EventView::new(&s.st, who)
                .redact(&s.events)
                .iter()
                .any(|e| matches!(e,Event::LookedAt{cards,..} if cards==&[HIDDEN;3]))
        );
    }
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        let bottom = g.st.zones.libraries[0][3];
        g.respond(Response::Order(vec![1, 0, 2]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.find(A, Hand, "Test Lynx").is_some());
        assert_eq!(g.st.zones.libraries[0][0], bottom);
        let land = g.find(A, Exile, "Forest").unwrap();
        let text = rules_text(g.st.card_def(g.find(A, Graveyard, SPELL).unwrap())).join(" ");
        assert!(
            text.contains("top three")
                && text.contains("bottom")
                && text.contains("exile one")
                && text.to_lowercase().contains("may play"),
            "{text}"
        );
        g.pick(
            "play exiled land",
            |_, o| matches!(o,OptionDesc::PlayLand{card} if *card==land),
        );
        assert!(g.find(A, Battlefield, "Forest").is_some());
    }
    assert_eq!(s.count(|e| matches!(e, Event::LookedAt { .. })), 1);
    assert_eq!(loaded.count(|e| matches!(e, Event::LookedAt { .. })), 0);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_609_3_short_library_has_no_third_card_to_exile() {
    for n in 0..3 {
        let mut s = play(EXILE, &["Test Lynx", "Forest"][..n]);
        if n == 2 {
            s.respond(Response::Order(vec![1, 0]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, "Test Lynx").is_some(), n > 0);
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.zones.libraries[0].len(), usize::from(n == 2));
    }
}
#[test]
fn cr_608_2c_choose_graveyard_or_top_before_the_bottom() {
    for (dest, grave) in [("Graveyard", true), ("Library | LibraryPosition$ 0", false)] {
        let mut s = play(dest, &["Forest", "Test Owl", "Test Lynx", "Forest"]);
        let owl = s.st.zones.libraries[0][1];
        s.respond(Response::Order(vec![0, 1, 2]));
        assert!(s.find(A, Hand, "Forest").is_some());
        assert_eq!(s.find(A, Graveyard, "Test Lynx").is_some(), grave);
        assert_eq!(s.st.zones.libraries[0][0], owl);
        if !grave {
            assert_eq!(
                s.name(*s.st.zones.libraries[0].last().unwrap()),
                "Test Lynx"
            );
        }
    }
}
#[test]
fn cr_701_24_devour_then_put_any_lands_onto_the_battlefield_and_shuffle() {
    for n in 0..=2 {
        let mut sc = scene(FIND);
        sc.cards(A, Library, &["Test Owl", "Forest", "Test Lynx", "Forest"]);
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Hungry Root");
        let mut s = Script::new(sc.build());
        s.cast("Test Hungry Root").pay().pass_all();
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        assert_eq!(player_view(&s.st, A).revealed.len(), 3);
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count(),
            n
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::LibraryArranged { .. })), 0);
    }
}
#[test]
fn refuse_unknown_links_and_unmatched_skip_flags() {
    for bad in [
        split(EXILE).replace("True | SubAbility$ Middle", "False | SubAbility$ Middle"),
        split(EXILE).replace("NoLooking$ True", "NoLooking$ False"),
        split(EXILE).replace("NoLooking$ True", "NoLooking$ True | Optional$ True"),
        split(EXILE).replace("DigNum$ 2", "DigNum$ 1"),
        FIND.replace("Shuffle | Defined$ You", "Shuffle | Defined$ Opponent"),
        FIND.replace("Shuffle | Defined$ You", "Draw | Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_611_2a_permission_only_this_turn() {
    let mut s = play(EXILE, &["Forest", "Test Owl", "Test Lynx", "Forest"]);
    s.respond(Response::Order(vec![0, 1, 2]));
    assert!(s.can_cast("Test Owl"));
    for _ in 0..80 {
        if s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.st.zones.libraries[0].len() == 1
        {
            assert!(s.find(A, Exile, "Test Owl").is_some());
            assert!(!s.can_cast("Test Owl"));
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            _ => panic!("unexpected {:?}", s.kind()),
        };
    }
    panic!("missed next turn");
}
#[test]
fn no_matches_still_looks_and_shuffles() {
    let mut sc = scene(FIND);
    sc.cards(A, Library, &["Test Owl", "Test Lynx", "Test Lynx"]);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Hungry Root");
    let mut s = Script::new(sc.build());
    s.cast("Test Hungry Root").pay().pass_all();
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(s.options().is_empty());
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
