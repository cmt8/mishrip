//! D-2306. CR 609.4b, 702.174. See docs/rules-notes/d2306-gift-exile.md.
use card_model::{Gift, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Fog Trade";
const TRADE: &str = "Name:Test Fog Trade
ManaCost:0
Types:Sorcery
K:Gift
SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card
A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | ValidTgts$ Opponent | Chooser$ You | ChangeType$ Card.nonLand | ChangeNum$ 1 | Mandatory$ True | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.
SVar:Permit:DB$ Effect | StaticAbilities$ Cast | RememberObjects$ Remembered | Duration$ Permanent | ForgetOnMoved$ Exile | ConditionZone$ Stack | ConditionPresent$ Card.Self+PromisedGift | ConditionCompare$ EQ1 | SubAbility$ End
SVar:Cast:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Gift a card. Target opponent reveals their hand. You choose a nonland card from it and exile it. If the gift was promised, you may cast that card for as long as it remains exiled using mana of any type.";
const GREY: &str = "Name:Test Fog Toll\nManaCost:C\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Fog Lamp\nManaCost:1\nTypes:Artifact\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[TRADE, GREY, LAMP], &[]),
        2306,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Island");
    sc.card(B, Hand, "Forest");
    sc
}
fn resolve(s: &mut Script, gift: Option<PlayerId>) {
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::Gift(Gift::Card));
    s.pick("gift", |_, o| {
        *o == gift.map_or(OptionDesc::Decline, |player| OptionDesc::Player { player })
    });
    s.target_player(B).pay().pass_all();
}
#[test]
fn a_gift_to_another_opponent_only_changes_the_permission() {
    for promised in [false, true] {
        let mut sc = scene();
        let grey = sc.card(B, Hand, "Test Fog Toll");
        sc.card(B, Hand, "Test Fog Lamp");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("Gift a card") && text.contains("mana of any type"),
            "{text}"
        );
        resolve(&mut s, promised.then_some(C));
        assert_eq!(s.st.zones.hands[C.index()].len(), usize::from(promised));
        assert_eq!(s.who(), A);
        assert_eq!(
            s.kind(),
            ChoiceKind::ChooseFrom {
                owner: B,
                zone: Hand
            }
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(s.options().len(), 2);
        s.pick("the gray spell", |_, o| {
            *o == OptionDesc::Card { card: grey }
        });
        assert!(s.find(B, Exile, "Test Fog Toll").is_some());
        assert_eq!(s.can_cast("Test Fog Toll"), promised);
        if promised {
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.cast("Test Fog Toll").pay().pass_all();
                assert!(g.find(B, Graveyard, "Test Fog Toll").is_some());
                assert!(!g.can_cast("Test Fog Toll"));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn the_freshly_drawn_card_is_available_before_the_hand_is_shown() {
    let mut sc = scene();
    sc.card(B, Library, "Test Fog Toll");
    let mut s = Script::new(sc.build());
    resolve(&mut s, Some(B));
    if s.kind()
        == (ChoiceKind::ChooseFrom {
            owner: B,
            zone: Hand,
        })
    {
        s.pick(
            "new card",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Fog Toll"),
        );
    }
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 1);
    assert!(s.can_cast("Test Fog Toll"));
}
#[test]
fn no_eligible_card_still_shows_the_hand() {
    let mut s = Script::new(scene().build());
    resolve(&mut s, None);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
}
#[test]
fn keep_gift_condition_and_selection_strict() {
    for bad in [
        TRADE.replace("EQ1", "EQ0"),
        TRADE.replace("Mandatory$ True", "Mandatory$ False"),
        TRADE.replace("You choose", "You may choose"),
        TRADE.replace("IsRemembered+nonLand", "IsRemembered"),
        TRADE.replace("MayPlayIgnoreType", "MayPlayIgnoreColor"),
        TRADE.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
