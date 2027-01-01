//! D-962. See docs/rules-notes/d962-linked-death.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Porcelain Ark";
const FOX: &str = "Test Porcelain Fox";
const BEAR: &str = "Test Porcelain Bear";
const KILL: &str = "Test Broken Tile";
const RETURN: &str = "Test Fired Clay";
const ARK: &str = "Name:Test Porcelain Ark\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.!token | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Recall | TriggerDescription$ You may save the fallen. If you do, release other passengers.\n\
 SVar:Recall:DB$ ChangeZone | Origin$ Exile | Destination$ Graveyard | Defined$ Imprinted | ConditionDefined$ TriggeredNewCardLKICopy | ConditionCompare$ EQ1 | ConditionPresent$ Card.inRealZone Graveyard | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearImprinted$ True | ConditionDefined$ TriggeredNewCardLKICopy | ConditionCompare$ EQ1 | ConditionPresent$ Card.inRealZone Graveyard | SubAbility$ Keep\n\
 SVar:Keep:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredNewCardLKICopy | Imprint$ True\n\
 A:AB$ CopyPermanent | Cost$ T | Defined$ Imprinted.ExiledWithSource | Choices$ Card | AtEOT$ Exile | PumpKeywords$ Haste | SpellDescription$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Exile | Destination$ Any | ValidCard$ Card.IsImprinted+ExiledWithSource | Static$ True | Execute$ Left\n\
 SVar:Left:DB$ Pump | ForgetImprinted$ TriggeredCard\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Reset | Static$ True\n\
 SVar:Reset:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const FIRST: &str = "Name:Test Porcelain Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const NEXT: &str = "Name:Test Porcelain Bear\nManaCost:4\nTypes:Creature Bear\nPT:4/2\nOracle:";
const BREAK: &str = "Name:Test Broken Tile\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const RECOVER: &str = "Name:Test Fired Clay\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ARK, FIRST, NEXT, BREAK, RECOVER], &[]),
        962,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, FOX);
    sc.card(A, Battlefield, BEAR);
    sc.cards(A, Hand, &[KILL, KILL, KILL, RETURN]);
    sc.turn(A, Step::PostcombatMain);
    Script::new(sc.build())
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn save(s: &mut Script, card: &str) {
    s.cast(KILL)
        .target(card)
        .pass_all()
        .pass_all()
        .pick("save the card", |_, o| *o == OptionDesc::Accept);
}
#[test]
fn cr_118_12_death_exile_precedes_return_and_the_activation_uses_the_link_on_resolution() {
    let mut s = scene();
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("If you do")
            && text.contains("each other card")
            && text.contains("a copy of a card exiled")
            && text.contains("haste"),
        "{text}"
    );
    save(&mut s, FOX);
    let fox = s.find(B, Exile, FOX).unwrap();
    s.activate(NAME).pay();
    let mark = s.events.len();
    save(&mut s, BEAR);
    let bear = s.find(A, Exile, BEAR).unwrap();
    assert!(s.find(B, Graveyard, FOX).is_some());
    let order: Vec<_> = s.events[mark..]
        .iter()
        .filter_map(|e| match e {
            Event::ZoneChange { old, new, .. } if *old == fox || *new == bear => Some(*new == bear),
            _ => None,
        })
        .collect();
    assert_eq!(order, [true, false]);
    s.pass_all();
    let token = tokens(&s)[0];
    assert_eq!(chars(&s.st, token).name, BEAR);
    assert!(chars(&s.st, token).has(Keyword::Haste));
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, [token]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert!(tokens(g).is_empty());
        assert_eq!(g.st.object(bear).zone, Exile);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_400_7_declining_or_losing_the_graveyard_card_keeps_the_previous_one() {
    for decline in [false, true] {
        let mut s = scene();
        save(&mut s, FOX);
        let fox = s.find(B, Exile, FOX).unwrap();
        s.cast(KILL).target(BEAR).pass_all();
        if decline {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        } else {
            s.cast(RETURN).target(BEAR).pass_all().pass_all();
            assert!(s.find(A, Hand, BEAR).is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(fox).zone, Exile);
        s.activate(NAME).pay().pass_all();
        let token = tokens(&s)[0];
        assert_eq!(chars(&s.st, token).name, FOX);
        assert_eq!(chars(&s.st, token).controller, A);
        s.cast(KILL).target_object(token).pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(fox).zone, Exile);
    }
}
#[test]
fn cr_113_7a_copy_uses_the_original_link_even_when_the_source_leaves() {
    let mut s = scene();
    save(&mut s, FOX);
    s.activate(NAME)
        .pay()
        .cast(KILL)
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&s).len(), 1);
    assert!(s.find(B, Exile, FOX).is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn cr_607_2a_no_card_gives_no_copy() {
    let mut s = scene();
    s.activate(NAME).pay().pass_all();
    assert!(tokens(&s).is_empty());
}
#[test]
fn reject_missing_guards_cleanup_and_unsupported_copy_rules() {
    for bad in [
        ARK.replace("Creature.!token", "Creature"),
        ARK.replace("ConditionCompare$ EQ1", "ConditionCompare$ GE1"),
        ARK.replace("Card.inRealZone Graveyard", "Card.inRealZone Exile"),
        ARK.replace("Imprint$ True", "Imprint$ False"),
        ARK.replace("ForgetImprinted$ TriggeredCard", "ForgetImprinted$ Self"),
        ARK.replace("AtEOT$ Exile", "AtEOT$ Sacrifice"),
        ARK.replace("Choices$ Card", "Choices$ Creature"),
        ARK.replace("PumpKeywords$ Haste", "PumpKeywords$ Flying"),
        ARK.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
