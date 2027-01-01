//! D-375. One choice from the cards just milled. Synthetic scripts.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Old Pages";
const PICK: &str = "Name:Test Old Pages\nManaCost:0\nTypes:Instant\n\
 A:SP$ Mill | NumCards$ 3 | RememberMilled$ True | SubAbility$ Take | SpellDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Land.IsRemembered | Optional$ True | SelectPrompt$ Pick one | SubAbility$ More\n\
 SVar:More:DB$ GainLife | LifeAmount$ 2 | SubAbility$ Clean\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Mill three cards. You may put a land card from among them into your hand. You gain 2 life.";
const PAID: &str = "Name:Test Old Pages\nManaCost:0\nTypes:Instant\n\
 A:SP$ Mill | NumCards$ 3 | RememberMilled$ True | SubAbility$ Take | SpellDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | UnlessCost$ 1 PayLife<3> | UnlessPayer$ You | UnlessSwitched$ True | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeType$ Card.IsRemembered | SubAbility$ Clean\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Mill three cards. Then you may pay {1} and 3 life. If you do, put a card from among those cards into your hand.";
const RELIC: &str = "Name:Test Lost Relic\nManaCost:3\nTypes:Artifact\nOracle:Text.";
const FOX: &str = "Name:Test Snow Fox\nManaCost:2 W\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const ASH: &str = "Name:Test White Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene(card: &str, library: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[card, RELIC, FOX, ASH], &[]),
        375,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Library, library);
    sc.library(B, "Forest", 10);
    sc
}
#[test]
fn choose_across_a_replaced_mill_but_never_take_preexisting_cards() {
    for exile in [false, true] {
        let mut sc = scene(PICK, &["Plains", "Test Snow Fox", "Swamp"]);
        sc.card(A, Graveyard, "Mountain");
        sc.card(A, Exile, "Island");
        if exile {
            sc.card(B, Battlefield, "Test White Ash");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("you may put a land card from among the milled cards"),
            "{text}"
        );
        s.cast(NAME).pass_all().keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 2);
        let at = if exile { Exile } else { Graveyard };
        let plains = s.find(A, at, "Plains").unwrap();
        let swamp = s.find(A, at, "Swamp").unwrap();
        for id in [plains, swamp] {
            assert!(s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id)));
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pick(
            "take the swamp",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==swamp),
        );
        assert!(s.find(A, Hand, "Swamp").is_some());
        assert!(s.find(A, at, "Plains").is_some());
        assert_eq!(s.st.player(A).life, 22);
    }
}
#[test]
fn declining_or_missing_the_match_preserves_the_rest_of_the_chain() {
    for hit in [true, false] {
        let name = if hit { "Forest" } else { "Test Lost Relic" };
        let sc = scene(PICK, &[name]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if hit {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, 22);
        assert!(s.find(A, Graveyard, name).is_some());
    }
}
#[test]
fn the_payment_is_optional_but_the_card_after_payment_is_mandatory() {
    for (mana, pay) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene(PAID, &["Island", "Test Lost Relic", "Test Snow Fox"]);
        if mana {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().keep_graveyard_order();
        if mana {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            s.pick("decide", |_, o| {
                if pay {
                    matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
                } else {
                    matches!(o, OptionDesc::Decline)
                }
            })
            .pay();
        }
        if pay {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), 3);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick(
                "take the fox",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Snow Fox"),
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, if pay { 17 } else { 20 });
        assert_eq!(s.find(A, Hand, "Test Snow Fox").is_some(), pay);
    }
}
#[test]
fn mandatory_selection_honors_every_alternative_and_a_short_library() {
    let both = PICK
        .replace(
            "Land.IsRemembered",
            "Creature.IsRemembered,Artifact.IsRemembered",
        )
        .replace("Optional$ True", "Mandatory$ True")
        .replace("You may put a land card", "Put a creature or artifact card");
    let sc = scene(&both, &["Island", "Test Lost Relic"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Test Lost Relic").is_some());
    assert!(s.find(A, Graveyard, "Island").is_some());
}
#[test]
fn require_a_preceding_mill_and_all_choices_in_the_remembered_set() {
    assert!(
        forge_test_blockers(PICK).is_empty(),
        "{:?}",
        forge_test_blockers(PICK)
    );
    for (from, to) in [
        ("RememberMilled$ True | ", ""),
        ("DB$ ChangeZone", "DB$ ChangeZone | ChangeNum$ 2"),
        ("Land.IsRemembered", "Land.IsRemembered,Artifact"),
        ("Optional$ True", "Optional$ True | Mandatory$ True"),
        ("Origin$ Graveyard,Exile", "Origin$ Graveyard,Hand"),
        ("Hidden$ True", "Hidden$ False"),
        ("SubAbility$ More", "SubAbility$ More | Chooser$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers(&PICK.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
