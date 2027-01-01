//! D-961. See docs/rules-notes/d961-linked-discard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Shore Kettle";
const LAND: &str = "Test Shore Map";
const BIRD: &str = "Test Shore Crane";
const KETTLE: &str = "Name:Test Shore Kettle\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Discarded | ValidCard$ Card.YouCtrl | Execute$ Keep | TriggerZones$ Battlefield | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Keep:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredCard\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Exile | Destination$ Graveyard | Hidden$ True | ChangeType$ Card.ExiledWithSource | ChangeNum$ 1 | Imprint$ True | Mandatory$ True | SubAbility$ First | SpellDescription$ Text.\n\
 SVar:First:DB$ Token | ConditionDefined$ Imprinted | ConditionPresent$ Land | TokenScript$ test_salt | SubAbility$ Next\n\
 SVar:Next:DB$ Token | ConditionDefined$ Imprinted | ConditionPresent$ Card.nonLand | TokenScript$ test_shell | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const CARD1: &str =
    "Name:Test Shore Map\nManaCost:no cost\nTypes:Artifact Land\nK:Cycling:0\nOracle:Text.";
const CARD2: &str =
    "Name:Test Shore Crane\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Cycling:0\nOracle:Text.";
const REMOVE: &str = "Name:Test Shore Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Shore Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_salt",
        "Name:Test Salt\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
    (
        "test_shell",
        "Name:Test Shell\nManaCost:no cost\nTypes:Creature Crab\nPT:1/2\nColors:blue\nOracle:",
    ),
];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KETTLE, CARD1, CARD2, REMOVE, STEAL], &TOKENS),
        961,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn cycle(s: &mut Script, card: &str) {
    s.activate(card)
        .pay()
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(A, Exile, card).is_some());
}
fn tokens(s: &Script, p: PlayerId) -> Vec<String> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token && s.st.object(id).owner == p)
        .map(|id| s.name(id).to_string())
        .collect()
}
#[test]
fn cr_607_3_one_choice_after_activation_and_only_one_token() {
    for which in [LAND, BIRD] {
        let mut sc = scene();
        sc.cards(A, Hand, &[LAND, BIRD]);
        let unrelated = sc.card(A, Exile, "Forest");
        let mut s = Script::new(sc.build());
        cycle(&mut s, LAND);
        cycle(&mut s, BIRD);
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            words.contains("a card exiled with")
                && words.contains("land card")
                && words.contains("nonland card"),
            "{words}"
        );
        s.activate(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(s.options().len(), 2);
        let h = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(s.st.state_hash(), h);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "linked card",
                |g, o| matches!(o,OptionDesc::Card{card}if g.name(*card)==which),
            );
            assert!(g.find(A, Graveyard, which).is_some());
            assert!(
                g.find(A, Exile, if which == LAND { BIRD } else { LAND })
                    .is_some()
            );
            assert_eq!(g.st.object(unrelated).zone, Exile);
            assert_eq!(
                tokens(g, A),
                [if which == LAND {
                    "Test Salt"
                } else {
                    "Test Shell"
                }]
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2d_no_matching_card_or_a_decline_still_allows_activation() {
    let mut sc = scene();
    sc.card(A, Hand, BIRD);
    sc.card(B, Exile, LAND);
    let mut s = Script::new(sc.build());
    s.activate(BIRD)
        .pay()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all()
        .activate(NAME)
        .pay()
        .pass_all();
    assert!(tokens(&s, A).is_empty() && s.find(A, Graveyard, BIRD).is_some());
    assert!(s.find(B, Exile, LAND).is_some());
}
#[test]
fn cr_400_3_return_to_owner_and_create_for_current_controller() {
    let mut sc = scene();
    sc.card(A, Hand, BIRD);
    sc.card(B, Hand, "Test Shore Theft");
    let mut s = Script::new(sc.build());
    cycle(&mut s, BIRD);
    s.pass()
        .cast("Test Shore Theft")
        .target(NAME)
        .pass_all()
        .pass()
        .activate(NAME)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, BIRD).is_some());
    assert_eq!(tokens(&s, B), ["Test Shell"]);
}
#[test]
fn cr_113_7a_source_may_leave_in_response_but_replay_cannot_read_an_old_link() {
    for replay in [false, true] {
        let mut sc = scene();
        sc.cards(A, Hand, &[LAND, "Test Shore Wind"]);
        let mut s = Script::new(sc.build());
        cycle(&mut s, LAND);
        if !replay {
            s.activate(NAME).pay();
        }
        s.cast("Test Shore Wind").target(NAME).pass_all();
        if replay {
            s.cast(NAME).pass_all().activate(NAME).pay();
        }
        s.pass_all();
        assert_eq!(tokens(&s, A).is_empty(), replay);
        assert_eq!(s.find(A, Exile, LAND).is_some(), replay);
    }
}
#[test]
fn changed_conditions_or_unpaired_references_are_blocked() {
    let tokens = TOKENS.map(|(n, t)| (n.to_string(), t.to_string()));
    for bad in [
        KETTLE.replace("Card.YouCtrl", "Card.OppCtrl"),
        KETTLE.replace("Card.nonLand", "Creature"),
        KETTLE.replace("Mandatory$ True", "Mandatory$ False"),
        KETTLE.replace("Imprint$ True", "Imprint$ False"),
        KETTLE.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        KETTLE.replace(
            "TokenScript$ test_salt",
            "TokenScript$ test_salt | TokenAmount$ 2",
        ),
    ] {
        let built = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!built.blocked.is_empty(), "{bad}");
    }
}
