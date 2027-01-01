//! D-1741. Only a successful exile makes the second, targeted trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEER:&str="Name:Test Dawn Seer
ManaCost:1 R
Types:Creature Bird
PT:2/2
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.
SVar:See:DB$ Scry | ScryNum$ 1 | SubAbility$ Burn
SVar:Burn:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant
SVar:Grant:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Permit | SubAbility$ Signal | ExileOnMoved$ Exile
SVar:Permit:Mode$ Continuous | MayPlay$ True | EffectZone$ Command | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.
SVar:Signal:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | Execute$ Rise | RememberObjects$ RememberedCard | SubAbility$ Clear | SpellDescription$ Text.
SVar:Rise:DB$ Pump | ValidTgts$ Creature.YouCtrl | NumAtt$ +X
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:TriggerRemembered$CardManaCost
Oracle:Look ahead. When you exile, target creature you control shines.";
const FLASH: &str = "Name:Test Flare
ManaCost:3
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";

fn scene(top: Option<&str>) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEER, FLASH], &[]),
        49,
    );
    sc.turn(A, Step::PrecombatMain);
    let seer = sc.card(A, Battlefield, "Test Dawn Seer");
    sc.library(B, "Forest", 15);
    if let Some(top) = top {
        sc.card(A, Library, top);
    }
    for _ in 0..3 {
        sc.card(A, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    (s, seer)
}

#[test]
fn exile_supplies_a_targeted_trigger_and_value_even_when_cast_in_response() {
    let (mut s, seer) = scene(Some("Test Flare"));
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    s.respond(Response::Pick(vec![]));
    let id = s.find(A, Exile, "Test Flare").unwrap();
    s.target_object(seer);
    assert_eq!(s.st.stack.len(), 1);
    s.pick(
        "play that card",
        |_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Flare").is_some());
    assert_eq!(chars(&s.st, seer).power, Some(2));
    s.pass_all();
    assert_eq!(chars(&s.st, seer).power, Some(5));
    let text = rules_text(s.st.card_def(seer)).join(" ");
    assert!(
        text.contains("When you exile a card this way")
            && text.contains("+X/+0 until end of turn, where X is that card's mana value"),
        "{text}"
    );
}

#[test]
fn no_card_and_a_zero_value_card_are_different() {
    let (s, _) = scene(None);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let (mut s, seer) = scene(Some("Forest"));
    s.respond(Response::Pick(vec![])).target_object(seer);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(chars(&s.st, seer).power, Some(2));
}

#[test]
fn only_one_exiled_card_has_that_mana_value() {
    for bad in [
        SEER.replace("DigNum$ 1", "DigNum$ 2"),
        SEER.replace("ConditionPresent$ Card | ", ""),
        SEER.replace("CardManaCost", "CardPower"),
        SEER.replace("RememberChanged$ True | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
