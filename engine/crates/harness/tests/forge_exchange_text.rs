//! D-1272. CR 612.3–5, 613.1c, 614.12 and 701.12h.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK: &str = "Name:Test Borrowed Mask\nManaCost:0\nTypes:Creature Human\nPT:4/4\n\
K:Vigilance\nK:ETBReplacement:Other:Select:Optional\n\
SVar:Select:DB$ ChooseCard | Choices$ Creature.Other | Defined$ You | ChoiceTitle$ Choose another creature | SubAbility$ Trade\n\
SVar:Trade:DB$ ExchangeTextBox | Defined$ Self & ChosenCard\n\
A:AB$ GainLife | Cost$ 1 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HERON: &str = "Name:Test Borrowed Heron\nManaCost:2 U\nTypes:Creature Bird\nPT:1/2\nK:Flying\nK:Hexproof\nK:etbCounter:P1P1:2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const POND: &str = "Name:Test Borrowed Pond\nManaCost:2\nTypes:Creature Fish\nPT:2/2\nOracle:Text.";
const COPY: &str = "Name:Test Borrowed Echo\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:ETBReplacement:Copy:Find:Optional\n\
SVar:Find:DB$ Clone | Choices$ Creature.Other | ChoiceTitle$ Select a creature | SpellDescription$ Text.\nOracle:Text.";
const BANISH: &str = "Name:Test Borrowed Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SHAPE: &str = "Name:Test Borrowed Shape\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Borrowed Pair\nManaCost:0\nTypes:Sorcery\nA:SP$ CopyPermanent | ValidTgts$ Creature | NumCopies$ 2 | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Borrowed Mask";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[MASK, HERON, POND, COPY, BANISH, SHAPE, PAIR], &[]),
        1272,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.card(p, Battlefield, "Forest");
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Borrowed Echo", "Test Borrowed Wind"]);
    sc
}
fn pick(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("other creature", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn an_untargeted_exchange_precedes_counters_and_entry_triggers() {
    let mut sc = scene();
    let other = sc.card(B, Battlefield, "Test Borrowed Heron");
    sc.counters(other, CounterKind::of_keyword(Keyword::Trample).unwrap(), 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("exchange its text box"), "{text}");
    s.cast(NAME).pass_all();
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pick(g, other);
        let new = g.find(A, Battlefield, NAME).unwrap();
        let c = chars(&g.st, new);
        assert_eq!(c.name, NAME);
        assert_eq!(
            (c.power, c.toughness, c.mana_value()),
            (Some(6), Some(6), 0)
        );
        assert!(c.has_subtype("Human") && !c.has_subtype("Bird"));
        assert!(c.has(Keyword::Flying) && !c.has(Keyword::Vigilance) && !c.has(Keyword::Trample));
        let before = chars(&g.st, other);
        assert_eq!(
            (before.controller, before.power, before.mana_value()),
            (B, Some(1), 3)
        );
        assert!(
            before.has(Keyword::Trample)
                && before.has(Keyword::Vigilance)
                && !before.has(Keyword::Flying)
        );
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 23);
        assert_eq!(g.st.player(B).life, 20);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==new)));
        g.pass().activate("Test Borrowed Heron").pay().pass_all();
        assert_eq!(g.st.player(B).life, 22);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn declining_or_having_no_other_creature_preserves_the_text() {
    for choose in [false, true] {
        let mut sc = scene();
        if choose {
            sc.card(A, Battlefield, "Test Borrowed Pond");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if choose {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert!(chars(&s.st, id).has(Keyword::Vigilance));
        assert_eq!(s.count(|e| matches!(e, Event::TextChanged { .. })), 0);
    }
}
#[test]
fn copying_uses_the_original_text_and_makes_a_fresh_choice() {
    let mut sc = scene();
    let fish = sc.card(B, Battlefield, "Test Borrowed Pond");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    pick(&mut s, fish);
    let mask = s.find(A, Battlefield, NAME).unwrap();
    assert!(chars(&s.st, mask).abilities.is_empty());
    s.cast("Test Borrowed Echo").pass_all();
    pick(&mut s, mask);
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("keep printed text", |_, o| *o == OptionDesc::Decline);
    let clone = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != mask && chars(&s.st, id).name == NAME)
        .unwrap();
    assert!(chars(&s.st, clone).has(Keyword::Vigilance));
    assert!(!chars(&s.st, mask).has(Keyword::Vigilance));
    s.cast("Test Borrowed Wind").target_object(mask).pass_all();
    assert!(chars(&s.st, fish).has(Keyword::Vigilance));
    assert!(chars(&s.st, s.find(A, Hand, NAME).unwrap()).has(Keyword::Vigilance));
}
#[test]
fn layer_three_changes_the_sources_of_type_and_power_abilities() {
    let mut sc = scene();
    let shape = sc.card(B, Battlefield, "Test Borrowed Shape");
    let friend = sc.card(A, Battlefield, "Test Borrowed Pond");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, shape).power, Some(2));
    s.cast(NAME).pass_all();
    pick(&mut s, shape);
    let mask = s.find(A, Battlefield, NAME).unwrap();
    assert!(chars(&s.st, mask).has_subtype("Elf"));
    assert!(!chars(&s.st, shape).has_subtype("Elf"));
    assert_eq!(chars(&s.st, shape).power, Some(1));
    assert_eq!(chars(&s.st, friend).power, Some(3));
}
#[test]
fn reject_incomplete_or_different_text_exchanges() {
    for bad in [
        MASK.replace(":Select:Optional", ":Select:Mandatory"),
        MASK.replace("Creature.Other", "Creature.YouCtrl"),
        MASK.replace("Defined$ You", "Defined$ Opponent"),
        MASK.replace("Self & ChosenCard", "Self"),
        MASK.replace("ExchangeTextBox", "ExchangeControl"),
        MASK.replace("ChooseCard |", "ChooseCard | Amount$ 2 |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn two_tokens_can_exchange_with_the_same_creature_in_replacement_order() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let fish = sc.card(B, Battlefield, "Test Borrowed Pond");
    sc.card(A, Hand, "Test Borrowed Pair");
    let mut s = Script::new(sc.build());
    s.cast("Test Borrowed Pair")
        .target_object(source)
        .pass_all();
    pick(&mut s, fish);
    // The second exchange sees the text left by the first.
    assert!(chars(&s.st, fish).has(Keyword::Vigilance));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pick(g, fish);
        let tokens =
            g.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| g.st.object(id).is_token)
                .collect::<Vec<_>>();
        assert_eq!(tokens.len(), 2);
        assert_eq!(
            tokens
                .iter()
                .filter(|&&id| chars(&g.st, id).has(Keyword::Vigilance))
                .count(),
            1
        );
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
