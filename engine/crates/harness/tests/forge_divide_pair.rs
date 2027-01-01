//! D-1118. Choose the opposing player only after revealing a pair.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::Seat, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Two Trails";
const SOURCE:&str="Name:Test Two Trails
ManaCost:0
Types:Creature Beast
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Find | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Card.!namedTest_Two_Trails | ChangeNum$ 2 | DifferentNames$ True | Exactly$ True | RememberChanged$ True | Reveal$ True | Shuffle$ False | SubAbility$ Player
SVar:Player:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | ChoiceTitle$ Pick a player | SubAbility$ Keep
SVar:Keep:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card.IsRemembered | Chooser$ ChosenPlayer | ChangeNum$ 1 | Mandatory$ True | NoLooking$ True | Shuffle$ False | SubAbility$ Rest
SVar:Rest:DB$ ChangeZoneAll | Origin$ Library | Destination$ Graveyard | ChangeType$ Card.IsRemembered | Shuffle$ True | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearChosenPlayer$ True
Oracle:On arrival you may search your library for exactly two cards with different names, reveal them and let an opponent split the pair, then shuffle.";
const SAFE: &str = "Name:Test Silver Shell\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Silver Cage\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";
const SPLIT: &str = "Name:Test Light Fog\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Dark Mist\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
fn start(library: &[&str], deny: bool) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, SAFE, DENY, SPLIT], &[]),
        1118,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Test Silver Shell");
    }
    if deny {
        sc.card(B, Battlefield, "Test Silver Cage");
    }
    let ids = sc.cards(A, Library, library);
    let id = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("may search your library for exactly two cards not named Test Two Trails with different names")
        && text.contains("An opponent chooses")&&!text.contains("target"),"{text}");
    s.cast(NAME).pass_all().pass_all();
    (s, ids)
}
fn see(s: &Script, cards: &[ObjectId]) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let v = seat_view(&s.st, seat);
        let mut model = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::Revealed { .. }) {
                model.apply(e);
            }
        }
        model.check_view(&s.st, &v);
        // Only the searcher and the omniscient replay see the library
        // while the first selection is incomplete.
        let cards = if s.kind() == ChoiceKind::SearchLibrary
            && matches!(seat, Seat::Player(A) | Seat::Everyone)
        {
            s.st.zones.list(Library, A)
        } else {
            cards
        };
        assert_eq!(v.revealed.len(), cards.len(), "{seat:?}");
        assert!(v.revealed.iter().all(|o| cards.contains(&o.id)));
    }
}
#[test]
fn the_pair_is_private_until_complete_and_an_untargeted_opponent_assigns_it() {
    let (mut s, ids) = start(&[NAME, "Plains", "Island", "Plains", "Swamp"], false);
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("search", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.options().len(), 4);
    assert!(!s.options().contains(&OptionDesc::Card { card: ids[0] }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.pick("first", |_, o| *o == OptionDesc::Card { card: ids[1] });
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(!s.options().contains(&OptionDesc::Card { card: ids[3] }));
    see(&s, &[]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("second", |_, o| *o == OptionDesc::Card { card: ids[2] });
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChoosePlayer, A));
        see(g, &ids[1..3]);
        g.pick("opponent", |_, o| *o == OptionDesc::Player { player: C });
        assert_eq!(
            (g.kind(), g.who()),
            (ChoiceKind::ChooseFound { to_hand: true }, C)
        );
        assert_eq!(g.options().len(), 2);
        see(g, &ids[1..3]);
        g.pick("hand", |_, o| *o == OptionDesc::Card { card: ids[1] });
        assert!(g.find(A, Hand, "Plains").is_some());
        assert!(g.find(A, Graveyard, "Island").is_some());
        assert_eq!(g.st.zones.list(Library, A).len(), 3);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        see(g, &[]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        1
    );
}
#[test]
fn missing_or_declining_to_find_a_pair_still_shuffles() {
    for library in [
        vec![NAME, "Forest", "Forest"],
        vec![
            "Test Light Fog // Test Dark Mist",
            "Test Light Fog // Test Dark Mist",
        ],
        vec!["Island", "Forest"],
    ] {
        let (mut s, _) = start(&library, false);
        s.pick("search", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().is_empty(), library[0] != "Island");
        s.respond(Response::Pick(Vec::new()));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.st.zones.list(Library, A).len(), library.len());
    }
}
#[test]
fn declined_and_prohibited_searches_do_not_shuffle() {
    for deny in [true, false] {
        let (mut s, _) = start(&["Forest", "Island"], deny);
        if !deny {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Shuffled { .. } | Event::SearchedLibrary { .. } | Event::Revealed { .. }
            )),
            0
        );
    }
}
#[test]
fn other_search_counts_or_choice_and_reveal_scopes_remain_blocked() {
    for (old, new) in [
        ("Exactly$ True", "Exactly$ False"),
        ("ChangeNum$ 2", "ChangeNum$ 3"),
        ("Reveal$ True", "Reveal$ False"),
        ("ChosenPlayer", "Targeted"),
        ("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        ("Choices$ Player.Opponent", "Choices$ Player"),
        ("NoLooking$ True", "NoLooking$ False"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
