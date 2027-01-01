//! D-727. See docs/rules-notes/d727-milled-group.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lost Map";
const MAP: &str = "Name:Test Lost Map\nManaCost:0\nTypes:Instant\nK:Spree\n\
A:SP$ Charm | Choices$ Dig,Play | MinCharmNum$ 1 | CharmNum$ 2\n\
SVar:Dig:DB$ Mill | ModeCost$ 1 | NumCards$ 4 | RememberMilled$ True | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ ChangeZone | Hidden$ True | Origin$ Graveyard,Exile | Destination$ Hand | ChangeNum$ 2 | ChangeType$ Creature.IsRemembered,Land.IsRemembered | SelectPrompt$ Recover cards | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Play:DB$ ChangeZone | ModeCost$ 1 | Origin$ Hand | Destination$ Battlefield | ChangeNum$ 2 | ChangeType$ Creature | SelectPrompt$ Choose up to two creatures | SpellDescription$ Text.\nOracle:Spree\\n+ {1} — Mill four cards. You may put up to two creature and/or land cards from among the milled cards into your hand.\\n+ {1} — You may put up to two creature cards from your hand onto the battlefield.";
const ASH: &str = "Name:Test Lost Script\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.\nSVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const FOX: &str = "Name:Test Lost Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
const WOOD: &str =
    "Name:Test Lost Wood\nManaCost:no cost\nTypes:Land Creature Treefolk\nPT:2/2\nOracle:";
fn scene(away: bool, cards: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MAP, ASH, FOX, WOOD], &[]),
        727,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 5);
    sc.cards(A, Library, cards);
    sc.card(A, Graveyard, "Island");
    sc.card(A, Exile, "Swamp");
    if away {
        sc.card(B, Battlefield, "Test Lost Script");
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Forest");
    let spell = sc.card(A, Hand, NAME);
    let s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("up to two") && words.contains("milled cards"),
        "{words}"
    );
    s
}
#[test]
fn optional_group_uses_one_limit_across_both_types_and_survives_save() {
    for away in [true, false] {
        for n in 0..=2 {
            let mut s = scene(
                away,
                &[
                    "Test Lost Fox",
                    "Test Lost Wood",
                    "Test Lost Script",
                    "Plains",
                ],
            );
            s.cast(NAME)
                .pick(
                    "mill",
                    |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes.as_slice()==[0]),
                )
                .pay()
                .pass_all()
                .keep_graveyard_order();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            assert_eq!(s.options().len(), 3);
            let at = if away { Exile } else { Graveyard };
            for name in ["Test Lost Fox", "Test Lost Wood", "Plains"] {
                let id = s.find(A, at, name).unwrap();
                assert!(s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id)));
            }
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.respond(Response::Pick((0..n).collect()));
                assert_eq!(g.st.zones.hands[A.index()].len(), n);
                assert!(
                    g.find(A, Exile, "Swamp").is_some() && g.find(A, Graveyard, "Island").is_some()
                );
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn next_mode_can_put_both_just_recovered_cards_onto_the_battlefield() {
    let mut s = scene(false, &["Test Lost Fox", "Test Lost Wood"]);
    s.cast(NAME)
        .pick(
            "both",
            |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes.as_slice()==[0,1]),
        )
        .pay()
        .pass_all()
        .keep_graveyard_order();
    for _ in 0..2 {
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick(vec![0, 1]));
    }
    assert!(s.find(A, Battlefield, "Test Lost Fox").is_some());
    assert!(s.find(A, Battlefield, "Test Lost Wood").is_some());
}
#[test]
fn unsupported_payment_and_unrelated_cards_fail_closed() {
    for bad in [
        MAP.replace("Hidden$ True", "Hidden$ True | Mandatory$ True"),
        MAP.replace("Hidden$ True", "Hidden$ True | Optional$ True"),
        MAP.replace("Land.IsRemembered", "Land"),
        MAP.replace(
            "Hidden$ True",
            "Hidden$ True | UnlessCost$ 1 | UnlessPayer$ You | UnlessSwitched$ True",
        ),
        MAP.replace("ChangeNum$ 2", "ChangeNum$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
