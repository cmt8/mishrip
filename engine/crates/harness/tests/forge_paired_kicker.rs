//! D-2703. CR 607.2i, 702.33. See docs/rules-notes/d2703-paired-kicker.md.
use card_model::{
    Color,
    KickerPayment::{self, *},
    OptionalCostKind::{Kicker, KickerPair},
    color_identity,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marsh Savant";
const SAVANT: &str = "Name:Test Marsh Savant\nManaCost:1 C\nTypes:Creature Wizard\nPT:1/2\nK:Kicker:G:1 U\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self+kicked 1 | Execute$ Exile | TriggerDescription$ Text.\n\
 SVar:Exile:DB$ ChangeZone | ValidTgts$ Artifact.OppCtrl,Enchantment.OppCtrl | Origin$ Battlefield | Destination$ Exile\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self+kicked 2 | Execute$ Bounce | TriggerDescription$ Text.\n\
 SVar:Bounce:DB$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
const ENTER: &str = "Name:Test Marsh Savant\nManaCost:1 C\nTypes:Creature Wizard\nPT:1/2\nK:Kicker:G:1 U\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked 1 | Execute$ Small | TriggerDescription$ Text.\n\
 SVar:Small:DB$ GainLife | LifeAmount$ 2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked 2 | Execute$ Big | TriggerDescription$ Text.\n\
 SVar:Big:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const DUNE: &str = "Name:Test Marsh Dunes\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Marsh Rat\nManaCost:B\nTypes:Creature Rat\nPT:1/1\nOracle:Text.";
const GEM: &str = "Name:Test Marsh Gem\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const STOP: &str = "Name:Test Marsh Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Marsh Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const RECALL: &str = "Name:Test Marsh Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Marsh Sale\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Creature | Type$ Spell | Activator$ You | Amount$ 3 | Description$ Text.\nOracle:Text.";
const LANDS: [&str; 5] = ["Test Marsh Dunes", "Island", "Forest", "Island", "Forest"];

fn setup(card: &str, lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, DUNE, RAT, GEM, STOP, ECHO, RECALL, CUT], &[]),
        2703,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, lands);
    sc.card(A, Hand, NAME);
    sc
}

fn choose(s: &mut Script, paid: Option<KickerPayment>) {
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    assert_eq!(s.options().len(), 4);
    let i = match paid {
        Some(First) => 0,
        Some(Second) => 1,
        Some(Both) => 2,
        None => 3,
    };
    s.respond(Response::Pick(vec![i])).pay();
    assert_eq!(s.st.stack[0].optional, paid.map(KickerPair));
}

fn order(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
}

fn resolve(s: &mut Script) {
    for _ in 0..4 {
        if s.st.stack.is_empty() {
            return;
        }
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
}

#[test]
fn choose_either_neither_or_both_and_aim_each_cast_trigger_separately() {
    for (paid, mana) in [
        (None, 2),
        (Some(First), 3),
        (Some(Second), 4),
        (Some(Both), 5),
    ] {
        let mut sc = setup(SAVANT, &LANDS);
        let own = sc.card(A, Battlefield, "Test Marsh Gem");
        let gem = sc.card(B, Battlefield, "Test Marsh Gem");
        let rat = sc.card(B, Battlefield, "Test Marsh Rat");
        let mut s = Script::new(sc.build());
        choose(&mut s, paid);
        let spell = s.st.stack[0].id;
        assert_eq!(chars(&s.st, spell).mana_value(), 2);
        assert!(chars(&s.st, spell).colors.is_empty());
        assert_eq!(
            color_identity(s.st.card_def(spell)),
            [Color::Blue, Color::Green]
        );
        let spent: usize = s
            .events
            .iter()
            .filter_map(|e| {
                if let Event::ManaPaid { mana, .. } = e {
                    Some(mana.len())
                } else {
                    None
                }
            })
            .sum();
        assert_eq!(spent, mana);
        if paid == Some(Both) {
            order(&mut s);
        }
        let first = matches!(paid, Some(First | Both));
        let second = matches!(paid, Some(Second | Both));
        for _ in 0..usize::from(first) + usize::from(second) {
            assert!(
                !s.has(
                    |_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==own)
                )
            );
            if s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==rat)) {
                s.target_object(rat);
            } else {
                s.target_object(gem);
            }
        }
        assert_eq!(
            s.st.stack.len(),
            1 + usize::from(first) + usize::from(second)
        );
        resolve(&mut s);
        assert_eq!(s.find(B, Exile, "Test Marsh Gem").is_some(), first);
        assert_eq!(s.find(B, Hand, "Test Marsh Rat").is_some(), second);
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}

#[test]
fn legality_needs_payment_but_no_cast_trigger_target_and_the_trigger_survives_a_counter() {
    let mut s = Script::new(setup(SAVANT, &LANDS[..3]).build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.options()[1], OptionDesc::Decline);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].optional, Some(KickerPair(First)));
    s.pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    let mut sc = setup(SAVANT, &LANDS);
    sc.card(A, Hand, "Test Marsh Denial");
    sc.card(B, Battlefield, "Test Marsh Rat");
    let mut s = Script::new(sc.build());
    choose(&mut s, Some(Second));
    s.target("Test Marsh Rat")
        .cast("Test Marsh Denial")
        .target(NAME)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert!(s.find(B, Hand, "Test Marsh Rat").is_some());
}

#[test]
fn resolving_a_copy_preserves_the_entry_choice_but_never_casts_the_copy() {
    let mut sc = setup(ENTER, &LANDS);
    sc.card(A, Hand, "Test Marsh Echo");
    let mut s = Script::new(sc.build());
    choose(&mut s, Some(Both));
    s.cast("Test Marsh Echo").target(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|so| so.optional == Some(KickerPair(Both)))
    );
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        order(g);
        g.pass_all().pass_all().pass_all();
        order(g);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 54);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn fixed_choice_survives_departure_and_is_forgotten_on_recast() {
    let mut sc = setup(ENTER, &LANDS);
    sc.cards(A, Battlefield, &LANDS);
    sc.card(A, Hand, "Test Marsh Recall");
    let mut s = Script::new(sc.build());
    choose(&mut s, Some(Second));
    s.pass_all()
        .cast("Test Marsh Recall")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 45);
    choose(&mut s, None);
    s.pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn generic_reduction_applies_once_and_does_not_merge_distinct_kickers() {
    let pair = ENTER.replace("Kicker:G:1 U", "Kicker:1:2");
    for (choice, gain) in [(First, 2), (Second, 5), (Both, 7)] {
        let mut sc = setup(&pair, &LANDS);
        sc.card(A, Battlefield, "Test Marsh Sale");
        let mut s = Script::new(sc.build());
        choose(&mut s, Some(choice));
        s.pass_all();
        if choice == Both {
            order(&mut s);
        }
        resolve(&mut s);
        assert_eq!(s.st.player(A).life, 40 + gain);
        let units = if choice == Both { 2 } else { 1 };
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e, Event::ManaPaid { mana, .. } if mana.len() == units))
        );
    }
}

#[test]
fn either_is_kicked_both_is_twice() {
    let special = ENTER
        .replace("Card.Self+kicked 1", "Card.Self+kicked")
        .replace(
            "Card.Self+kicked 2",
            "Card.Self+kicked | CheckSVar$ X | SVarCompare$ EQ2",
        )
        .replace("Oracle:Text.", "SVar:X:Count$TimesKicked\nOracle:Text.");
    for (choice, gain) in [
        (None, 0),
        (Some(First), 2),
        (Some(Second), 2),
        (Some(Both), 7),
    ] {
        let mut s = Script::new(setup(&special, &LANDS).build());
        choose(&mut s, choice);
        s.pass_all();
        if choice == Some(Both) {
            order(&mut s);
        }
        resolve(&mut s);
        assert_eq!(s.st.player(A).life, 40 + gain);
    }
}

#[test]
fn unlinked_or_unsupported_pairs_fail_closed() {
    for card in [
        SAVANT.replace("Kicker:G:1 U", "Kicker:G"),
        SAVANT.replace("Kicker:G:1 U", "Kicker:G:G"),
        SAVANT.replace("Kicker:G:1 U", "Kicker:G:X U"),
        SAVANT.replace("Kicker:G:1 U", "Kicker:G:U:B"),
        SAVANT.replace("Kicker:G:1 U", "Kicker:G:Sac<1/Land>"),
        SAVANT.replace("kicked 1", "kicked 3"),
        SAVANT.replace("kicked 2", "kicked 1 | Mystery$ True"),
        ENTER.replace("Kicker:G:1 U", "Kicker:G"),
        ENTER.replace("Kicker:G:1 U", "Kicker:G:U\nK:Kicker:R"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn save_before_payment_and_copy_the_spell_without_a_second_cast_trigger() {
    let mut sc = setup(SAVANT, &LANDS);
    sc.card(B, Battlefield, "Test Marsh Gem");
    sc.card(A, Hand, "Test Marsh Echo");
    let mut s = Script::new(sc.build());
    s.cast(NAME).respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay().target("Test Marsh Gem");
        assert_eq!(g.st.stack.len(), 2);
        g.cast("Test Marsh Echo").target(NAME).pay().pass_all();
        assert_eq!(g.st.stack.len(), 3);
        assert_eq!(g.st.stack.last().unwrap().optional, Some(KickerPair(First)));
        resolve(g);
        assert!(g.find(B, Exile, "Test Marsh Gem").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
