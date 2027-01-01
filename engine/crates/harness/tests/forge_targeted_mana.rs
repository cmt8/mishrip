//! D-1786. A targeted activation uses the stack, even if it adds mana.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType::{Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT:&str="Name:Test Painted Bowl
ManaCost:2
Types:Artifact
A:AB$ Mana | Cost$ T Sac<X/Artifact> | XMin$ 1 | Chooser$ You | ValidTgts$ Player | Produced$ Any | Amount$ Sum | SpellDescription$ Text.
SVar:X:Count$xPaid
SVar:Sum:SVar$X/Times.2
Oracle:{T}, Sacrifice one or more artifacts: Choose a color. Target player adds two mana of the chosen color for each artifact sacrificed this way.";
const FALL: &str = "Name:Test Pale Stone\nManaCost:0\nTypes:Artifact\nR:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Hide | Description$ Text.\nSVar:Hide:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile\nOracle:Text.";
const GUARD: &str = "Name:Test Gold Mist\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Dry Creek\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COST: &str = "Name:Test Filled Cup\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(gift: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[gift, FALL, GUARD, STOP, COST], &[]),
        1786,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Painted Bowl");
    sc.card(B, Battlefield, "Test Pale Stone");
    sc.card(A, Hand, "Test Filled Cup");
    sc.cards(B, Hand, &["Test Gold Mist", "Test Dry Creek"]);
    sc
}
#[test]
fn a_sacrificed_source_and_a_redirected_sacrifice_both_fund_the_target() {
    let mut sc = scene(GIFT);
    sc.card(A, Battlefield, "Test Pale Stone");
    let mut s = Script::new(sc.build());
    let bowl = s.find(A, Battlefield, "Test Painted Bowl").unwrap();
    let text = rules_text(s.st.card_def(bowl)).join(" ");
    assert!(
        text.contains("Choose a color")
            && text.contains("target player adds")
            && text.contains("X can't be 0"),
        "{text}"
    );
    assert!(!s.can_cast("Test Filled Cup"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
    s.activate("Test Painted Bowl");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 2 });
    assert!(engine_core::step(&mut s.st, Response::Number(0)).is_err());
    s.x(2).target_player(B).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        assert!(g.find(A, Graveyard, "Test Painted Bowl").is_some());
        assert!(g.find(A, Exile, "Test Pale Stone").is_some());
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.player(B).mana_pool.total(), 0);
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::ChooseColor);
        assert_eq!(g.who(), A);
        assert_eq!(g.options().len(), 5);
        *g = Script::new(load_json(&save_json(&g.st)).unwrap());
        g.pick("green", |_, o| *o == OptionDesc::Mana { mana: Green });
        assert_eq!(g.st.player(B).mana_pool.amounts[Green.index()], 4);
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn costs_stay_paid_after_a_counterspell_or_an_illegal_target() {
    for counter in [true, false] {
        let mut s = Script::new(scene(GIFT).build());
        s.activate("Test Painted Bowl")
            .x(1)
            .target_player(B)
            .pay()
            .respond(Response::Pick(vec![0]));
        let ability = s.st.stack[0].id;
        s.pass();
        if counter {
            s.cast("Test Dry Creek").target_object(ability).pass_all();
        } else {
            s.cast("Test Gold Mist").pass_all().pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Graveyard, "Test Painted Bowl").is_some());
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(B).mana_pool.total(), 0);
    }
}
#[test]
fn a_targeted_player_normally_chooses_their_own_color() {
    let gift = "Name:Test Painted Bowl\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | ValidTgts$ Player | Produced$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:{T}: Target player adds two mana of any one color.";
    let mut s = Script::new(scene(gift).build());
    s.activate("Test Painted Bowl").target_player(B).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.who(), B);
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert_eq!(s.st.player(B).mana_pool.amounts[Red.index()], 2);
}
#[test]
fn no_unbound_x_dropped_chooser_or_invalid_recipient() {
    for bad in [
        GIFT.replace("XMin$ 1", "XMin$ 2"),
        GIFT.replace("Count$xPaid", "Count$CardPower"),
        GIFT.replace("Chooser$ You", "Chooser$ Opponent"),
        GIFT.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        GIFT.replace("Produced$ Any", "Produced$ C"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
