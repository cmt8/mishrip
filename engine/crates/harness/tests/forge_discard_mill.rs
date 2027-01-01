//! D-1850. The discard, then a separate targeted reflexive mill.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fleet Scribe";
const LOOT: &str = "Name:Test Fleet Scribe\nManaCost:2\nTypes:Creature Scout\nPT:1/3\n\
A:AB$ Draw | Cost$ T | SubAbility$ Toss | SpellDescription$ Text.\n\
SVar:Toss:DB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Payoff\n\
SVar:Payoff:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | Execute$ Erase | RememberObjects$ Remembered | SubAbility$ End | TriggerDescription$ Text.\n\
SVar:Erase:DB$ Mill | ValidTgts$ Player | NumCards$ X\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:X:TriggerRemembered$CardManaCost\nOracle:Draw a card, then discard a card. When you discard a card this way, target player mills cards equal to its mana value.";
const BIG: &str = "Name:Test Frost Wolf\nManaCost:3 U\nTypes:Creature Wolf\nPT:3/4\nOracle:";
const REMOVE: &str = "Name:Test White Page\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BOX: &str = "Name:Test Dark Box\nManaCost:3\nTypes:Artifact\nR:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Hide | Optional$ True | Description$ Text.\nSVar:Hide:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
fn setup() -> Scenario {
    assert_eq!(forge_test_blockers(LOOT), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOT, BIG, REMOVE, BOX], &[]),
        1850,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test White Page");
    sc.card(A, Library, "Test Frost Wolf");
    sc
}
#[test]
fn choose_target_after_discard_and_keep_the_value_if_the_card_leaves() {
    let mut s = Script::new(setup().build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("When you discard a card this way")
            && text.contains("target player mills")
            && text.contains("that card's mana value"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    let card = s.find(A, Hand, "Test Frost Wolf").unwrap();
    s.pick("discard", |_, o| *o == OptionDesc::Card { card });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.target_player(B);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].facts.amount, 4);
        let dead = g.find(A, Graveyard, "Test Frost Wolf").unwrap();
        g.cast("Test White Page").target_object(dead).pass_all();
        assert!(g.find(A, Exile, "Test Frost Wolf").is_some());
        assert_eq!(g.st.zones.list(Library, B).len(), 10);
        g.pass_all();
        assert_eq!(g.st.zones.list(Library, B).len(), 6);
        assert_eq!(g.st.zones.list(Graveyard, B).len(), 4);
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
    assert_eq!(saved.events, &s.events[mark..]);
}

#[test]
fn cr_701_9c_a_hidden_discard_still_triggers_but_discloses_no_value() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Dark Box");
    let initial = sc.build();
    let mut s = Script::new(initial.clone());
    s.activate(NAME).pass_all();
    let card = s.find(A, Hand, "Test Frost Wolf").unwrap();
    s.pick("discard", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(s.kind(), ChoiceKind::DiscardOnTop);
    s.pick("hide", |_, o| *o == OptionDesc::Card { card })
        .target_player(B);
    assert_eq!(s.st.stack[0].facts.amount, 0);
    let seen = EventView::new(&initial, Seat::Player(B)).redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::Discarded {
            player: A,
            card: HIDDEN
        }
    )));
    s.pass_all();
    assert_eq!(s.st.zones.list(Library, B).len(), 10);
}

#[test]
fn reject_unbound_counts_and_unrelated_triggers() {
    for (from, to) in [
        ("NumCards$ 1", "NumCards$ 2"),
        (
            "ConditionPresent$ Card",
            "ConditionPresent$ Card | ConditionCompare$ EQ0",
        ),
        ("CardManaCost", "CardPower"),
        ("ValidTgts$ Player", "ValidTgts$ Opponent"),
        ("RememberObjects$ Remembered", "RememberObjects$ Targeted"),
    ] {
        assert!(
            !forge_test_blockers(&LOOT.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
