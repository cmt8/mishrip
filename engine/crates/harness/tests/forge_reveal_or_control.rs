//! D-1047. Reveal on entry and the independent control check.
use card_model::{
    AbilityDef, AsEnters, ChoiceOf, Chosen, Color, ReplaceWith, describe::rules_text,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType as M,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hawk Ledge";
const LAND: &str = "Name:Test Hawk Ledge\nManaCost:no cost\nTypes:Land\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Show | ReplacementResult$ Updated | Description$ Text.\n\
 SVar:Show:DB$ Reveal | RevealValid$ Bird | Optional$ True | RememberRevealed$ True | SubAbility$ Down\n\
 SVar:Down:DB$ Tap | ETB$ True | Defined$ Self | ConditionCheckSVar$ Count | ConditionSVarCompare$ EQ0 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Count:Count$RememberedSize/Plus.Already\n\
 SVar:Already:Count$Valid Bird.inZoneBattlefield+YouCtrl\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:You may reveal a Bird card as this enters.";
const COLOR: &str = "K:ETBReplacement:Other:ChooseColor\n\
 SVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ Chosen | SpellDescription$ Text.\nOracle:You may reveal a Bird card as this enters. Choose a color. Add one mana of the chosen color.";
const HAWK: &str = "Name:Test Mist Hawk\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const MASK: &str = "Name:Test Wing Mask\nManaCost:0\nTypes:Kindred Artifact Bird\nOracle:";
const TRICK: &str = "Name:Test Bird Ring\nManaCost:0\nTypes:Artifact\nOracle:";
const MIMIC: &str = "Name:Test Fluid Shape\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Text.";
const TAP: &str = "Name:Test Slowdown\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ Moved | ValidCard$ Land.OppCtrl | Destination$ Battlefield | ReplaceWith$ Flat | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Flat:DB$ Tap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
fn scene(choose_color: bool) -> (Scenario, ObjectId) {
    let land = if choose_color {
        LAND.replace(
            "A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:You may reveal a Bird card as this enters.",
            COLOR,
        )
    } else {
        LAND.into()
    };
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&land, HAWK, MASK, MIMIC, TRICK, TAP], &[]),
        1047,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let id = sc.card(A, Hand, NAME);
    (sc, id)
}
fn play(sc: Scenario, card: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("reveal a Bird card") && text.contains("or you control a Bird"),
        "{text}"
    );
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card });
    s
}
fn tapped(s: &Script) -> bool {
    s.st.object(s.find(A, Battlefield, NAME).unwrap()).tapped
}
#[test]
fn the_existing_subtype_matters_even_without_any_other_card_in_hand() {
    for (player, name, down) in [
        (A, "Test Bird Ring", true),
        (B, "Test Mist Hawk", true),
        (A, "Test Mist Hawk", false),
        (A, "Test Wing Mask", false),
        (A, "Test Fluid Shape", false),
    ] {
        let (mut sc, id) = scene(false);
        sc.card(player, Battlefield, name);
        let s = play(sc, id);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(tapped(&s), down);
    }
}

#[test]
fn reveal_is_optional_even_with_a_matching_permanent_and_only_the_shown_card_is_public() {
    for (control, show) in [(false, false), (true, false), (false, true), (true, true)] {
        let (mut sc, id) = scene(false);
        if control {
            sc.card(A, Battlefield, "Test Mist Hawk");
        }
        let card = sc.card(A, Hand, "Test Fluid Shape");
        let mask = sc.card(A, Hand, "Test Wing Mask");
        sc.card(A, Hand, "Test Bird Ring");
        let mut s = play(sc, id);
        assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card },
                OptionDesc::Card { card: mask },
                OptionDesc::Decline
            ]
        );
        let v = player_view(&s.st, B);
        assert!(v.decision.is_none() && v.revealed.is_empty());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("reveal or decline", |_, o| {
            *o == if show {
                OptionDesc::Card { card }
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(tapped(&s), !control && !show);
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{player:A,cards} if *cards==[card])),
            usize::from(show)
        );
        assert_eq!(s.st.zones.list(Hand, A).len(), 3);
    }
}
#[test]
fn no_match_offers_a_private_decline() {
    let (mut sc, id) = scene(false);
    sc.card(A, Hand, "Test Bird Ring");
    let mut s = play(sc, id);
    assert_eq!(s.options(), [OptionDesc::Decline]);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(tapped(&s));
}
fn order(s: &mut Script, reveal: bool) {
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("replacement",|s,o|matches!(o,OptionDesc::Replacement{ability,..}
 if reveal==matches!(s.st.catalog.ability(*ability),AbilityDef::Replacement{with:ReplaceWith::EntersTappedUnlessYou(AsEnters::RevealOrControl(_)),..})));
}
#[test]
fn either_order_keeps_the_color_choice_and_the_reveal() {
    for reveal_first in [false, true] {
        let (mut sc, id) = scene(true);
        let card = sc.card(A, Hand, "Test Mist Hawk");
        let mut s = play(sc, id);
        order(&mut s, reveal_first);
        for reveal in [reveal_first, !reveal_first] {
            if reveal {
                s.pick("hawk", |_, o| *o == OptionDesc::Card { card });
            } else {
                s.pick("blue", |_, o| {
                    *o == OptionDesc::Color { color: Color::Blue }
                });
            }
        }
        let land = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.object(land).chosen(ChoiceOf::Color),
            Some(Chosen::Color(Color::Blue))
        );
        assert!(!tapped(&s));
        s.tap(NAME, M::Blue);
        assert_eq!(s.st.player(A).mana_pool.amounts[M::Blue.index()], 1);
    }
}
#[test]
fn a_reveal_does_not_override_an_independent_tapped_entry() {
    let (mut sc, id) = scene(false);
    sc.card(B, Battlefield, "Test Slowdown");
    let card = sc.card(A, Hand, "Test Mist Hawk");
    let mut s = play(sc, id);
    order(&mut s, false);
    s.pick("show", |_, o| *o == OptionDesc::Card { card });
    assert!(tapped(&s));
}
#[test]
fn reject_different_conditions_and_incomplete_reveal_chains() {
    for (old, new) in [
        ("Optional$ True", "Optional$ False"),
        ("RevealValid$ Bird", "RevealValid$ Artifact"),
        ("Count$Valid Bird", "Count$Valid Cat"),
        (
            "Bird.inZoneBattlefield+YouCtrl",
            "Bird.inZoneBattlefield+OppCtrl",
        ),
        ("EQ0", "GE1"),
        ("RememberedSize/Plus", "RememberedSize/Minus"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let bad = LAND.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
