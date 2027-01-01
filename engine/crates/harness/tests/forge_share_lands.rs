//! D-2713. Each opponent completes a private search and distributes
//! their lands before the next optional search. One final shuffle.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Marsh Elf";
const ELF: &str = "Name:Test Marsh Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Flash\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ask | TriggerDescription$ Text.\n\
SVar:Ask:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Search | ChangeZoneTable$ True | SubAbility$ End\n\
SVar:Search:DB$ ChangeZone | DefinedPlayer$ Player.IsRemembered | Optional$ True | Origin$ Library | Destination$ Library | LibraryPosition$ 0 | ChangeType$ Land.Basic+RememberedPlayerCtrl | ChangeNum$ 3 | RememberChanged$ True | NoReveal$ True | ShuffleNonMandatory$ True | SubAbility$ Choose\n\
SVar:Choose:DB$ ChooseCard | Defined$ Player.IsRemembered | Choices$ Card.IsRemembered+RememberedPlayerCtrl | ChoiceZone$ Library | Amount$ 1 | Mandatory$ True | ChoiceTitle$ Pick one | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Give\n\
SVar:Give:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | NoLooking$ True | Defined$ ChosenCard | GainControl$ True | Tapped$ True | NoShuffle$ True | SubAbility$ Keep\n\
SVar:Keep:DB$ ChangeZoneAll | Origin$ Library | Destination$ Battlefield | ChangeType$ Card.IsRemembered+RememberedPlayerCtrl | Tapped$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True\nSVar:End:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:Flash. Place a land onto the battlefield under your control. Then each player who searched their library this way shuffles.";
const GROVE: &str = "Name:Test Marsh Grove\nManaCost:no cost\nTypes:Land Forest\nOracle:";
const LOCK: &str = "Name:Test Marsh Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Opponent | AddKeyword$ CantSearchLibrary | Description$ Text.\nOracle:Text.";
const SPY: &str = "Name:Test Marsh Spy\nManaCost:2\nTypes:Creature Elf\nPT:2/2\n\
S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You\n\
R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Catch | ActiveZones$ Battlefield\n\
SVar:Catch:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Gift\n\
SVar:Gift:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True\nOracle:Text.";

fn scene(caster: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[ELF, GROVE, LOCK, SPY], &[]),
        2713,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, &["Forest", "Swamp"]);
    sc.cards(
        B,
        Library,
        &[
            "Forest",
            "Test Marsh Grove",
            "Island",
            "Plains",
            "Swamp",
            NAME,
        ],
    );
    sc.cards(C, Library, &["Mountain", "Forest"]);
    sc.cards(D, Library, &["Test Marsh Grove", NAME]);
    sc.card(caster, Hand, NAME);
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    if s.find(A, Hand, NAME).is_none() {
        s.pass();
    }
    s.cast(NAME).pass_all().pass_all();
    s
}
fn answer(s: &mut Script, player: PlayerId, accept: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, player));
    s.pick("search", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn search_counts(s: &Script) -> [usize; 4] {
    [A, B, C, D].map(|p| s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==p)))
}
fn shuffle_counts(s: &Script) -> [usize; 4] {
    [A, B, C, D].map(|p| s.count(|e| matches!(e,Event::Shuffled{player} if *player==p)))
}
fn private(s: &Script, p: PlayerId) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Player(D),
        Seat::Spectator,
    ] {
        let mut model = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::SearchFound { .. }) {
                model.apply(e)
            }
        }
        let view = seat_view(&s.st, seat);
        model.check_view(&s.st, &view);
        if seat != Seat::Player(p) {
            assert!(view.decision.is_none() && view.revealed.is_empty());
        }
    }
}
fn land(s: &Script, owner: PlayerId, name: &str, controller: PlayerId) {
    let id = s.find(owner, Battlefield, name).unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).controller, controller);
}

#[test]
fn resolve_one_offer_before_the_next_and_shuffle_after_all_entries() {
    let mut s = start(scene(A));
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to three basic land cards") && text.contains("under your control"),
        "{text}"
    );
    answer(&mut s, B, true);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::SearchLibrary, B));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    assert_eq!(s.options().len(), 4);
    private(&s, B);
    let ids: Vec<_> = ["Plains", "Island", "Swamp"]
        .map(|name| {
            s.options()
                .iter()
                .position(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name))
                .unwrap()
        })
        .into();
    s.respond(Response::Pick(ids));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::GiveLand { player: A }, B));
    assert_eq!(s.options().len(), 3);
    private(&s, B);
    let start = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "give plains",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Plains"),
        );
        assert_eq!((g.kind(), g.who()), (ChoiceKind::MayAbility, C));
        land(g, B, "Island", B);
        land(g, B, "Plains", A);
        land(g, B, "Swamp", B);
        assert_eq!(shuffle_counts(g), [0; 4]);
        answer(g, C, true);
        g.pick(
            "give only land",
            |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Mountain"),
        );
        land(g, C, "Mountain", A);
        assert_eq!(shuffle_counts(g), [0; 4]);
        answer(g, D, false);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(shuffle_counts(g), [0, 1, 1, 0]);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(search_counts(&s), [0, 1, 1, 0]);
    assert_eq!(&s.events[start..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn active_opponent_decides_first_and_both_voluntary_and_empty_misses_shuffle() {
    let mut s = start(scene(B));
    answer(&mut s, A, true);
    s.respond(Response::Pick(vec![]));
    answer(&mut s, C, false);
    answer(&mut s, D, true);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(s.options().is_empty());
    private(&s, D);
    assert_eq!(shuffle_counts(&s), [0; 4]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(search_counts(&s), [1, 0, 0, 1]);
    assert_eq!(shuffle_counts(&s), [1, 0, 0, 1]);
}
#[test]
fn blocked_opponents_cannot_accept_or_shuffle() {
    let mut sc = scene(A);
    sc.card(C, Battlefield, "Test Marsh Lock");
    let mut s = start(sc);
    answer(&mut s, C, true);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(search_counts(&s), [0, 0, 1, 0]);
    assert_eq!(shuffle_counts(&s), [0, 0, 1, 0]);
}
#[test]
fn a_replaced_find_leaves_nothing_to_distribute_but_still_counts_as_searching() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, "Test Marsh Spy");
    let mut s = start(sc);
    answer(&mut s, B, true);
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::ControlledSearch { owner: B }, A)
    );
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|id| s.st.object(*id).owner == A)
    );
    answer(&mut s, C, false);
    answer(&mut s, D, false);
    assert_eq!(shuffle_counts(&s), [0, 1, 0, 0]);
}

#[test]
fn reject_substituted_choosers_filters_or_destinations() {
    for bad in [
        ELF.replace("Defined$ Player.IsRemembered", "Defined$ You"),
        ELF.replace("Amount$ 1", "Amount$ 2"),
        ELF.replace("ChangeNum$ 3", "ChangeNum$ 0"),
        ELF.replace("GainControl$ True", "GainControl$ False"),
        ELF.replace("Land.Basic+RememberedPlayerCtrl", "Land.Basic"),
        ELF.replace("Tapped$ True", "Tapped$ False"),
        ELF.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        ELF.replace(
            "each player who searched their library this way shuffles",
            "shuffle your library",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
