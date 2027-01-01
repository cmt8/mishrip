//! D-2335. See docs/rules-notes/d2335-loyalty-copy-draw.md.
use card_model::{CounterKind, OptionalCostKind::Kicker, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const LOYALTY: CounterKind = CounterKind::LOYALTY;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Envoy";
const ENVOY:&str="Name:Trial Envoy
ManaCost:0
Types:Legendary Planeswalker Teferi
Loyalty:5
K:Kicker:1
T:Mode$ ChangesZone | ValidCard$ Card.Self+kicked | Origin$ Any | Destination$ Battlefield | Execute$ Twin | TriggerDescription$ Text.
SVar:Twin:DB$ CopyPermanent | Defined$ Self | NonLegendary$ True | SetLoyalty$ 2
A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | Ultimate$ True | NumCards$ 1 | Reveal$ True | RememberDrawn$ True | SubAbility$ Lose | SpellDescription$ Text.
SVar:Lose:DB$ RemoveCounter | Defined$ Self | CounterType$ LOYALTY | CounterNum$ N | SubAbility$ End
SVar:N:Remembered$CardManaCost
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Draw and reveal the card.";
const CHIP: &str = "Name:Trial Chip\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const LARGE: &str = "Name:Trial Clock\nManaCost:6\nTypes:Artifact\nOracle:Text.";
const COPY: &str = "Name:Trial Reflex\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Trial Cancel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Trial Echo\nManaCost:2\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\nSVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const TWICE: &str = "Name:Trial Pair\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Two | Description$ Text.\nSVar:Two:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";
fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ENVOY, CHIP, LARGE, COPY, BREAK, DOUBLE, TWICE], &[]),
        2335,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc.cards(A, Hand, &[NAME, "Trial Reflex"]);
    sc.card(B, Hand, "Trial Cancel");
    sc.library(A, card, 8);
    sc.library(B, "Forest", 8);
    sc
}
fn enter(sc: Scenario, kicked: bool) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kicker", |_, o| {
        if kicked {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay()
    .pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.stack.len(), usize::from(kicked));
    (s, id)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn activate(s: &mut Script, id: ObjectId) {
    s.pick(
        "loyalty",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id),
    );
}
fn reveals(s: &Script) -> usize {
    s.count(|e| matches!(e,Event::Revealed{player:A,cards}if cards.len()==1))
}
#[test]
fn kicked_entry_creates_one_nonlegendary_walker_and_later_copies_inherit_starting_loyalty() {
    let (mut s, id) = enter(setup("Trial Chip"), true);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("starting loyalty is 2") && text.contains("loyalty counters equal"),
        "{text}"
    );
    assert_eq!(s.st.object(id).counters_of(LOYALTY), 5);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    let first = tokens(&s)[0];
    assert_eq!(tokens(&s).len(), 1);
    assert!(
        !chars(&s.st, first)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    assert_eq!(s.st.object(first).counters_of(LOYALTY), 2);
    activate(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(LOYALTY), 4);
    activate(&mut s, first);
    s.pass_all();
    assert_eq!(s.st.object(first).counters_of(LOYALTY), 1);
    assert_eq!(reveals(&s), 2);
    assert_eq!(s.st.player(A).life, 20);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Trial Reflex").target_object(first).pass_all();
        assert_eq!(tokens(g).len(), 2);
        let second = tokens(g).into_iter().find(|&id| id != first).unwrap();
        assert_eq!(g.st.object(second).counters_of(LOYALTY), 2);
        assert!(
            !chars(&g.st, second)
                .supertypes
                .contains(&Supertype::Legendary)
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn changed_starting_loyalty_still_accepts_counter_replacements() {
    let mut sc = setup("Trial Chip");
    sc.card(A, Battlefield, "Trial Echo");
    let (mut s, id) = enter(sc, true);
    assert_eq!(s.st.object(id).counters_of(LOYALTY), 10);
    s.pass_all();
    assert_eq!(s.st.object(tokens(&s)[0]).counters_of(LOYALTY), 4);
}
#[test]
fn replaced_draw_does_not_reveal_or_remove_any_counters() {
    let mut sc = setup("Trial Clock");
    sc.card(A, Battlefield, "Trial Pair");
    let (mut s, id) = enter(sc, false);
    activate(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.st.object(id).counters_of(LOYALTY), 5);
    assert_eq!(reveals(&s), 0);
}
#[test]
fn remove_as_many_as_possible_or_reveal_after_source_leaves() {
    for destroy in [false, true] {
        let (mut s, id) = enter(setup("Trial Clock"), false);
        activate(&mut s, id);
        if destroy {
            s.pass().cast("Trial Cancel").target_object(id).pass_all();
        }
        s.pass_all();
        assert_eq!(reveals(&s), 1);
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.player(A).life, 20);
    }
}
#[test]
fn decline_variable_starting_loyalty_or_different_draw_chains() {
    for bad in [
        ENVOY.replace("SetLoyalty$ 2", "SetLoyalty$ X"),
        ENVOY.replace("NumCards$ 1", "NumCards$ 2"),
        ENVOY.replace("CardManaCost", "CardPower"),
        ENVOY.replace(
            "RemoveCounter | Defined$ Self",
            "RemoveCounter | Defined$ Targeted",
        ),
        ENVOY.replace("RememberDrawn$ True", "RememberDrawn$ AllReplaced"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
