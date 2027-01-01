//! D-2542. The search is private, the choice is public and the casts happen now.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL: &str = "Test Three Riddles";
const SEARCH: &str = "Name:Test Three Riddles
Types:Sorcery
ManaCost:0
A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | Hidden$ True | ChangeType$ Card.MonoColor | DifferentNames$ True | ChangeNum$ 3 | RememberChanged$ True | Shuffle$ False | SubAbility$ Return | SpellDescription$ Text.
SVar:Return:DB$ ChangeZone | Origin$ Exile | ChangeType$ Card.IsRemembered | Mandatory$ True | Chooser$ Opponent | Destination$ Library | Hidden$ True | ForgetChanged$ True | Shuffle$ True | SubAbility$ Cast
SVar:Cast:DB$ Play | ValidZone$ Exile | Valid$ Card.IsRemembered | Optional$ True | WithoutManaCost$ True | ValidSA$ Spell | Amount$ All | SubAbility$ Remove
SVar:Remove:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const FIRST: &str =
    "Name:Test Amber\nManaCost:3 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SECOND: &str =
    "Name:Test Emerald\nManaCost:1 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const THIRD: &str = "Name:Test Ruby\nManaCost:R\nTypes:Creature\nPT:1/1\nOracle:Text.";
const DENY: &str = "Name:Test Sapphire\nManaCost:U U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const MIXED: &str = "Name:Test Opal\nManaCost:G U\nTypes:Creature\nPT:2/2\nOracle:Text.";
const LOCK: &str = "Name:Test Closed Index\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";

const KEEPER: &str = "Name:Test Index Keeper\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You | Description$ Text.\n\
R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Catch | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Catch:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Give\n\
SVar:Give:DB$ Effect | Duration$ Permanent | StaticAbilities$ Permit | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
SVar:Permit:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True | Description$ Text.\nOracle:Text.";

fn start(locked: bool) -> Script {
    game_with(locked.then_some("Test Closed Index"))
}
fn game_with(opposing: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[SEARCH, FIRST, SECOND, THIRD, MIXED, DENY, LOCK, KEEPER],
            &[],
        ),
        2542,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 4);
    }
    sc.cards(
        A,
        Library,
        &[
            "Test Amber",
            "Test Amber",
            "Test Emerald",
            "Test Ruby",
            "Test Sapphire",
            "Test Opal",
            "Island",
        ],
    );
    sc.card(A, Exile, "Test Ruby");
    if let Some(name) = opposing {
        sc.card(B, Battlefield, name);
    }
    let id = sc.card(A, Hand, SPELL);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    assert!(text.to_lowercase().contains("opponent chooses"), "{text}");
    let mut g = Script::new(sc.build());
    g.cast(SPELL).pay().pass_all();
    g
}
fn pick(g: &mut Script, name: &str) {
    g.pick(
        name,
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
    );
}
fn select(g: &mut Script, names: &[&str]) {
    for name in names {
        assert_eq!((g.kind(), g.who()), (ChoiceKind::SearchLibrary, A));
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
        pick(g, name);
    }
    if g.kind() == ChoiceKind::SearchLibrary {
        g.respond(Response::Pick(vec![]));
    }
    if !names.is_empty() {
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChoosePlayer, A));
        g.pick("opponent", |_, o| *o == OptionDesc::Player { player: C });
    }
}
fn shuffled(g: &Script) {
    assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn the_opponent_sees_only_the_found_group_and_chooses_before_any_cast() {
    let mut g = start(false);
    assert_eq!(g.options().len(), 5);
    pick(&mut g, "Test Amber");
    assert_eq!(g.options().len(), 3);
    assert!(
        g.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Card{card} if g.name(*card)!="Test Amber"))
    );
    pick(&mut g, "Test Emerald");
    select(&mut g, &["Test Ruby"]);
    assert_eq!(g.who(), C);
    assert_eq!(g.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(g.options().len(), 3);
    assert_eq!(g.st.zones.exile.len(), 4);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let view = seat_view(&g.st, seat);
        assert!(view.revealed.is_empty());
        assert_eq!(view.decision.is_some(), seat == Seat::Player(C));
    }
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for s in [&mut g, &mut saved] {
        pick(s, "Test Ruby");
        shuffled(s);
        assert!(s.find(A, Library, "Test Ruby").is_some());
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        pick(s, "Test Amber");
        s.pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.options().len(), 1);
        s.st = load_json(&save_json(&s.st)).unwrap();
        pick(s, "Test Emerald");
        s.pay();
        assert_eq!(s.st.stack.len(), 2);
        assert!(s.find(A, Exile, SPELL).is_some());
        assert_eq!(s.st.zones.exile.len(), 2);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 42);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 45);
        s.st.check_invariants().unwrap();
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_resolving_spell_is_a_legal_target_until_its_final_instruction() {
    let mut g = start(false);
    select(&mut g, &["Test Sapphire", "Test Ruby"]);
    pick(&mut g, "Test Ruby");
    pick(&mut g, "Test Sapphire");
    g.target(SPELL).pay();
    assert!(g.find(A, Exile, SPELL).is_some());
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert!(g.find(A, Graveyard, "Test Sapphire").is_some());
    assert!(g.st.stack.is_empty());
}
#[test]
fn a_declined_cast_leaves_the_original_in_exile() {
    let mut g = start(false);
    select(&mut g, &["Test Amber", "Test Emerald", "Test Ruby"]);
    pick(&mut g, "Test Ruby");
    pick(&mut g, "Test Emerald");
    g.pay().respond(Response::Pick(vec![]));
    assert_eq!(g.st.stack.len(), 1);
    assert!(g.find(A, Exile, "Test Amber").is_some());
    assert!(g.find(A, Exile, SPELL).is_some());
    g.pass_all();
    assert_eq!(g.st.player(A).life, 42);
}
#[test]
fn zero_or_one_find_and_a_prohibited_search_each_shuffle_once_and_exile_the_source() {
    for (locked, names) in [
        (false, &[][..]),
        (false, &["Test Emerald"][..]),
        (true, &[][..]),
    ] {
        let mut g = start(locked);
        if !locked {
            select(&mut g, names);
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        assert!(g.find(A, Exile, SPELL).is_some());
        assert_eq!(g.st.zones.list(Library, A).len(), 7);
        assert_eq!(
            g.count(|e| matches!(e, Event::SearchedLibrary { .. })),
            usize::from(!locked)
        );
        shuffled(&g);
    }
}
#[test]
fn another_effect_exiling_the_search_results_grants_no_choice_or_cast_to_the_spell() {
    let mut s = game_with(Some("Test Index Keeper"));
    for name in ["Test Amber", "Test Emerald", "Test Sapphire"] {
        assert_eq!(
            (s.kind(), s.who()),
            (ChoiceKind::ControlledSearch { owner: A }, B)
        );
        pick(&mut s, name);
    }
    shuffled(&s);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, SPELL).is_some());
    for name in ["Test Amber", "Test Emerald", "Test Sapphire"] {
        let id = s.find(A, Exile, name).unwrap();
        assert_eq!(
            s.st.object(id).special_exile,
            Some(engine_core::objects::SpecialExile::SearchGrant { player: B })
        );
    }
}

#[test]
fn malformed_search_and_cast_chains_do_not_compile() {
    for (before, after) in [
        ("ChangeNum$ 3", "ChangeNum$ 4"),
        ("Shuffle$ False", "Shuffle$ True"),
        ("Chooser$ Opponent", "Chooser$ You"),
        ("ForgetChanged$ True", "ForgetChanged$ False"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("ValidZone$ Exile", "ValidZone$ Hand"),
        ("Amount$ All", "Amount$ 1"),
        ("Optional$ True", "Optional$ False"),
        ("Origin$ Stack", "Origin$ Exile"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&SEARCH.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
