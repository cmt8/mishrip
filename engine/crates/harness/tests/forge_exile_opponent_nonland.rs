//! D-1803. See docs/rules-notes/d1803-exile-opponent-nonland.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER:&str="Name:Test Wandering Archivist
ManaCost:3
Types:Legendary Planeswalker Archivist
Loyalty:4
A:AB$ DigUntil | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Opponent | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | IsCurse$ True | SubAbility$ Permit | SpellDescription$ Text.
SVar:Permit:DB$ Effect | StaticAbilities$ Price | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Finish
SVar:Price:Mode$ Continuous | MayPlay$ True | MayPlayWithoutManaCost$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | Description$ Text.
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Target opponent exiles cards from the top of their library until they exile a nonland card. You may cast it for free this turn.";
const HOST: &str = "Test Wandering Archivist";
const TONIC: &str = "Name:Test Cedar Tonic\nManaCost:8 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const TITHE: &str = "Name:Test Cedar Lesson\nManaCost:5 U\nTypes:Instant\nA:SP$ Draw | Cost$ 5 U Discard<1/Card> | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SCOUT: &str = "Name:Test Cedar Scout\nManaCost:6 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn spell() -> String {
    WALKER
        .replace("Legendary Planeswalker Archivist\nLoyalty:4", "Instant")
        .replace("ManaCost:3", "ManaCost:0")
        .replace(
            "AB$ DigUntil | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True",
            "SP$ DigUntil",
        )
}
fn scene(activated: bool) -> Scenario {
    let instant = spell();
    let source = if activated { WALKER } else { &instant };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[source, TONIC, TITHE, SCOUT], &[]),
        1803,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(A, "Swamp", 10);
    sc.library(C, "Island", 10);
    if activated {
        let id = sc.card(A, Battlefield, HOST);
        sc.counters(id, CounterKind::LOYALTY, 4);
    } else {
        sc.card(A, Hand, HOST);
    }
    sc
}
#[test]
fn only_the_first_nonland_is_free_for_the_controller_and_only_after_resolution() {
    for activated in [true, false] {
        let mut sc = scene(activated);
        let left = sc.card(B, Library, "Test Cedar Scout");
        sc.cards(B, Library, &["Test Cedar Tonic", "Plains", "Mountain"]);
        let other = sc.card(B, Exile, "Test Cedar Tonic");
        let mut s = Script::new(sc.build());
        let host = s
            .find(A, if activated { Battlefield } else { Hand }, HOST)
            .unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ").to_lowercase();
        assert!(
            text.contains("target opponent exiles")
                && text.contains("cast that card without paying its mana cost"),
            "{text}"
        );
        if activated {
            s.activate(HOST);
        } else {
            s.cast(HOST);
        }
        s.target_player(B).pay();
        assert!(!s.can_cast_with("Test Cedar Tonic"));
        s.pass_all();
        if activated {
            assert_eq!(s.st.object(host).counters_of(CounterKind::LOYALTY), 6);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.libraries[B.index()], [left]);
        let exiled = &s.st.zones.exile;
        assert_eq!(exiled.len(), 4);
        assert_eq!(
            exiled
                .iter()
                .skip(1)
                .map(|&id| s.name(id))
                .collect::<Vec<_>>(),
            ["Mountain", "Plains", "Test Cedar Tonic"]
        );
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        assert!(!s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==other)));
        assert!(!s.can_cast("Test Cedar Tonic"));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast_with("Test Cedar Tonic").pass_all();
        assert_eq!(s.st.player(A).life, 26);
        assert!(s.find(B, Graveyard, "Test Cedar Tonic").is_some());
    }
}
#[test]
fn an_empty_or_all_land_library_and_unpayable_extra_cost_offer_no_cast() {
    for group in [
        &[][..],
        &["Island", "Forest"][..],
        &["Test Cedar Lesson", "Island"][..],
    ] {
        let mut sc = scene(false);
        sc.cards(B, Library, group);
        let mut s = Script::new(sc.build());
        s.cast(HOST).target_player(B).pay().pass_all();
        assert!(s.st.zones.libraries[B.index()].is_empty());
        assert_eq!(s.st.zones.exile.len(), group.len());
        assert!(
            !s.has(|_, o| matches!(o, OptionDesc::CastWith { .. } | OptionDesc::PlayLand { .. }))
        );
    }
}
#[test]
fn ordinary_timing_and_cleanup_still_apply() {
    for name in ["Test Cedar Scout", "Test Cedar Tonic"] {
        let mut sc = scene(false);
        sc.cards(B, Library, &["Plains", name]);
        sc.turn(A, Step::End);
        let mut s = Script::new(sc.build());
        s.cast(HOST).target_player(B).pay().pass_all();
        assert_eq!(s.can_cast_with(name), name == "Test Cedar Scout");
        s.pass();
        assert_eq!(s.who(), B);
        assert!(!s.can_cast_with(name));
        for _ in 0..20 {
            if s.st.turn.active == B && s.kind() == ChoiceKind::Priority && s.who() == A {
                break;
            }
            if s.kind() == ChoiceKind::Priority {
                s.pass();
            } else {
                s.respond(Response::Pick(vec![]));
            }
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(s.who(), A);
        assert!(s.find(B, Exile, name).is_some());
        assert!(!s.can_cast_with(name));
    }
}
#[test]
fn require_a_matching_exile_and_single_turn_spell_only_permission() {
    for bad in [
        WALKER.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        WALKER.replace("RememberFound$ True", "RememberRevealed$ True"),
        WALKER.replace("Card.IsRemembered+nonLand", "Card.IsRemembered"),
        WALKER.replace(
            "MayPlayWithoutManaCost$ True",
            "MayPlayWithoutManaCost$ False",
        ),
        WALKER.replace("ForgetOnMoved$ Exile", "Duration$ Permanent"),
        WALKER.replace("exiles cards", "reveals cards"),
        spell().replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
