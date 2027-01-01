//! D-742. See docs/rules-notes/d742-search-offer.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Distant Trail";
const TRAIL: &str = "Name:Test Distant Trail\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.YouCtrl | ChangeNum$ 1 | Hidden$ True | NoShuffle$ True | SubAbility$ Ask | SpellDescription$ Text.\n\
 SVar:Ask:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land | DefinedPlayer$ Opponent | RememberSearcher$ True | Optional$ True | ChangeNum$ 1 | Hidden$ True | SubAbility$ More\n\
 SVar:More:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.YouCtrl | ChangeNum$ Count$RememberedSize | Hidden$ True | Shuffle$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Search your library for a land card and put it onto the battlefield. Each opponent may search their library for a land card and put it onto the battlefield. For each opponent who searches a library this way, search your library for a land card and put it onto the battlefield. Then each player who searched a library this way shuffles.";
const WATCH: &str = "Name:Test Trail Watcher\nManaCost:3\nTypes:Creature Fox\nPT:2/1\n\
 T:Mode$ SearchedLibrary | SearchOwnLibrary$ True | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Cost | TriggerDescription$ Text.\n\
 SVar:Cost:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 1\nOracle:Whenever an opponent searches their library, they lose 1 life.";
fn scene(card: &str, caster: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[card, WATCH], &[]),
        742,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 5);
    sc.cards(
        B,
        Library,
        &["Test Trail Watcher", "Island", "Plains", "Forest"],
    );
    sc.cards(C, Library, &["Swamp", "Forest"]);
    sc.card(D, Library, "Test Trail Watcher");
    sc.card(caster, Hand, NAME);
    sc
}
fn search(s: &mut Script, p: PlayerId, land: Option<&str>) {
    assert_eq!(s.who(), p);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickN { min: 0, max: 0 | 1 }
    ));
    for other in [A, B, C, D] {
        if other != p {
            let v = player_view(&s.st, other);
            assert!(v.decision.is_none() && v.revealed.is_empty());
        }
    }
    if let Some(name) = land {
        s.pick(
            "land",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
        );
    } else {
        s.respond(Response::Pick(vec![]));
    }
}
fn choose_offer(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), p);
    s.pick("offer", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn answer(s: &mut Script, p: PlayerId, yes: bool) {
    choose_offer(s, p, yes);
    assert!(
        s.events.iter().any(
            |e| matches!(e,Event::MayChosen{player,yes:choice,..} if *player==p && *choice==yes)
        )
    );
}
fn searches(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==p))
}
fn shuffles(s: &Script, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Shuffled{player} if *player==p))
}
#[test]
fn finish_the_offers_before_searches_and_reward_each_acceptance_even_on_a_miss() {
    let mut sc = scene(TRAIL, A);
    let watch = sc.card(A, Battlefield, "Test Trail Watcher");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("who searched a library this way shuffles"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    search(&mut s, A, Some("Forest"));
    assert!(s.find(A, Battlefield, "Forest").is_some());
    answer(&mut s, B, true);
    answer(&mut s, C, false);
    assert_eq!(searches(&s, B), 0);
    answer(&mut s, D, true);
    assert_eq!(s.st.pending_triggers.len(), 1);
    search(&mut s, B, Some("Island"));
    assert!(s.find(B, Battlefield, "Island").is_none());
    assert_eq!(s.st.pending_triggers.len(), 2);
    assert!(s.options().is_empty());
    let start = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        search(g, D, None);
        assert!(g.find(B, Battlefield, "Island").is_some());
        search(g, A, Some("Forest"));
        assert_eq!(g.options().len(), 3);
        assert!(!g.events.iter().any(|e| matches!(e, Event::Shuffled { .. })));
        search(g, A, Some("Forest"));
        for p in [A, B, D] {
            assert_eq!(shuffles(g, p), 1);
        }
        assert_eq!(shuffles(g, C), 0);
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        g.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
        for p in [B, D] {
            assert_eq!(g.st.player(p).life, 39);
        }
        assert_eq!(g.st.player(C).life, 40);
    }
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!([A, B, C, D].map(|p| searches(&s, p)), [3, 1, 0, 1]);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==watch)),
        2
    );
}
#[test]
fn no_acceptances_mean_one_shuffle_even_when_no_card_is_found() {
    let mut s = Script::new(scene(TRAIL, A).build());
    s.cast(NAME).pass_all();
    search(&mut s, A, None);
    for p in [B, C, D] {
        answer(&mut s, p, false);
    }
    assert!(s.st.stack.is_empty() && s.st.zones.battlefield.is_empty());
    assert_eq!([A, B, C, D].map(|p| shuffles(&s, p)), [1, 0, 0, 0]);
    assert_eq!([A, B, C, D].map(|p| searches(&s, p)), [1, 0, 0, 0]);
}
#[test]
fn start_with_the_opponent_after_the_controller_and_count_a_voluntary_miss() {
    let mut s = Script::new(scene(&TRAIL.replace("Types:Sorcery", "Types:Instant"), B).build());
    s.pass().cast(NAME).pass_all();
    search(&mut s, B, Some("Island"));
    answer(&mut s, C, true);
    answer(&mut s, D, false);
    answer(&mut s, A, true);
    search(&mut s, C, None);
    search(&mut s, A, Some("Forest"));
    search(&mut s, B, Some("Forest"));
    search(&mut s, B, Some("Plains"));
    assert_eq!([A, B, C, D].map(|p| searches(&s, p)), [1, 3, 1, 0]);
    assert_eq!([A, B, C, D].map(|p| shuffles(&s, p)), [1, 1, 1, 0]);
}
#[test]
fn malformed_offers_and_unverified_shuffle_wording_stay_blocked() {
    for bad in [
        TRAIL.replace("NoShuffle$ True", "NoShuffle$ False"),
        TRAIL.replace("RememberSearcher$ True", "RememberSearcher$ False"),
        TRAIL.replace("Optional$ True", "Optional$ False"),
        TRAIL.replace("Land.YouCtrl", "Land.Basic+YouCtrl"),
        TRAIL.replace("Count$RememberedSize", "1"),
        TRAIL.replace(
            "each player who searched a library this way shuffles",
            "you shuffle",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-628. Recheck a land deficit after the first search and entry.
const GUIDE: &str="Name:Test Meadow Scout
ManaCost:0
Types:Creature Scout
PT:1/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Look | CheckSVar$ Most | SVarCompare$ GTMine | TriggerDescription$ Text.
SVar:Most:PlayerCountOpponents$HighestValid Land.YouCtrl
SVar:Mine:Count$Valid Land.YouCtrl
SVar:Look:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeNum$ 1 | ChangeType$ Land.Plains | NoShuffle$ True | Tapped$ True | RememberChanged$ True | SubAbility$ Again
SVar:Again:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeNum$ 1 | ChangeType$ Land.Plains | NoShuffle$ True | Tapped$ True | RememberChanged$ True | Optional$ True | ConditionCheckSVar$ Most | ConditionSVarCompare$ GTMine | SubAbility$ Mix
SVar:Mix:DB$ Shuffle | Defined$ You | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:When this creature enters, if an opponent controls more lands than you, you may search your library for a Plains card and put it onto the battlefield tapped. Then if an opponent controls more lands than you, repeat this process once. If you search your library this way, shuffle.";
const LIFT: &str = "Name:Test Flooded Trail\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
fn scout(b: usize, c: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[GUIDE, LIFT], &[]),
        628,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Island", 5);
    }
    sc.cards(A, Library, &["Plains", "Plains"]);
    sc.card(A, Battlefield, "Forest");
    sc.cards(B, Battlefield, &vec!["Island"; b]);
    sc.cards(C, Battlefield, &vec!["Swamp"; c]);
    sc.cards(A, Hand, &["Test Meadow Scout", "Test Flooded Trail"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Meadow Scout").pass_all();
    s
}
#[test]
fn check_on_entry_and_again_while_the_trigger_resolves() {
    assert!(scout(1, 1).st.stack.is_empty());
    let mut s = scout(2, 1);
    assert_eq!(s.st.stack.len(), 1);
    let island = s.find(B, Battlefield, "Island").unwrap();
    s.cast("Test Flooded Trail")
        .target_object(island)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!((searches(&s, A), shuffles(&s, A)), (0, 0));
}
#[test]
fn an_entry_that_catches_up_ends_the_process_otherwise_offer_exactly_one_repeat() {
    for n in [2, 3, 6] {
        let mut s = scout(2, n);
        s.pass_all();
        choose_offer(&mut s, A, true);
        assert_eq!(s.options().len(), 2);
        search(&mut s, A, Some("Plains"));
        let land = s.find(A, Battlefield, "Plains").unwrap();
        assert!(s.st.object(land).tapped);
        if n > 2 {
            assert_eq!(shuffles(&s, A), 0);
            s.st = load_json(&save_json(&s.st)).unwrap();
            choose_offer(&mut s, A, true);
            assert_eq!(s.options().len(), 1);
            search(&mut s, A, Some("Plains"));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(searches(&s, A), if n > 2 { 2 } else { 1 });
        assert_eq!(shuffles(&s, A), 1);
    }
}
#[test]
fn a_failed_search_still_counts_and_declining_without_searching_does_not() {
    for first in [true, false] {
        let mut s = scout(2, 1);
        s.pass_all();
        choose_offer(&mut s, A, first);
        if first {
            search(&mut s, A, None);
        }
        choose_offer(&mut s, A, false);
        assert_eq!(shuffles(&s, A), usize::from(first));
        assert_eq!(searches(&s, A), usize::from(first));
        assert!(s.find(A, Battlefield, "Plains").is_none());
    }
}
#[test]
fn reject_mixed_subtypes_other_repeat_tests_and_ambiguous_shuffle_criteria() {
    for bad in [
        GUIDE.replacen("Land.Plains", "Land.Forest", 1),
        GUIDE.replace(
            "if an opponent controls more lands than you, repeat",
            "repeat",
        ),
        GUIDE.replace(
            "If you search your library this way, shuffle.",
            "If a card entered, shuffle.",
        ),
        GUIDE.replace(
            "ConditionSVarCompare$ GTMine",
            "ConditionSVarCompare$ GEMine",
        ),
        GUIDE.replace("Tapped$ True", "Tapped$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
