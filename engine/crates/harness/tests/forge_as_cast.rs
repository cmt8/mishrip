//! D-916. CR 601.2i, 608.2h, 707.10. Invented scripts.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Record";
const SPELL: &str = "Name:Test Cloud Record\nManaCost:2 G\nTypes:Instant\nK:Foretell:G\n\
 A:SP$ Draw | NumCards$ P | SubAbility$ Gain | SpellDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ L | Defined$ You\n\
 SVar:P:Count$LastStateBattlefieldWithFallback Creature.YouCtrl$GreatestCardPower\n\
 SVar:L:SVar$P/Times.M\nSVar:M:Count$wasCastFromExile.2.0\nOracle:Draw X cards, where X is the greatest power among creatures you controlled as you cast this spell. If this spell was cast from exile, you gain twice X life.\\nForetell {G}";
const SHRINK: &str = "Name:Test Cloud Shadow\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ -X | NumDef$ -X | IsCurse$ True | SpellDescription$ Text.\n\
 SVar:X:Count$LastStateBattlefieldWithFallback Creature.modified+YouCtrl/Plus.1\nOracle:Target creature gets -1/-1 until end of turn. It gets an additional -1/-1 for each modified creature you controlled as you cast this spell.";
const BIRD: &str = "Name:Test Cloud Raven\nManaCost:1\nTypes:Creature Bird\nPT:3/2\nOracle:";
const CRAB: &str = "Name:Test Cloud Crab\nManaCost:1\nTypes:Creature Crab\nPT:6/6\nOracle:";
const KILL: &str = "Name:Test Cloud Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Cloud Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, BIRD, CRAB, KILL, COPY, SHRINK], &[]),
        916,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 11);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Cloud Mist",
            "Test Cloud Echo",
            "Test Cloud Shadow",
        ],
    );
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.card(B, Battlefield, "Test Cloud Crab");
    sc
}
fn cast(s: &mut Script, foretell: bool) {
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("greatest power among creatures you controlled as you cast")
            && text.contains("twice X life"),
        "{text}"
    );
    if foretell {
        s.pick(
            "foretell",
            |_, o| matches!(o,OptionDesc::Foretell{card} if *card==id),
        )
        .pay();
        for _ in 0..24 {
            if s.st.turn.active == B && s.st.turn.step == Step::Upkeep && s.who() == A {
                break;
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass();
        }
        s.cast_with(NAME).pay();
    } else {
        s.cast(NAME).pay();
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].x, 0);
}
fn draws(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
#[test]
fn the_cast_measure_survives_a_response_and_only_exile_entitles_the_caster_to_life() {
    for foretold in [false, true] {
        let mut sc = scene();
        let bird = sc.card(A, Battlefield, "Test Cloud Raven");
        let mut s = Script::new(sc.build());
        cast(&mut s, foretold);
        s.cast("Test Cloud Mist").target_object(bird).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(draws(g), 3);
            assert_eq!(g.st.player(A).life, if foretold { 46 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn no_creature_and_no_cast_event_each_give_zero() {
    let mut empty = Script::new(scene().build());
    cast(&mut empty, true);
    empty.pass_all();
    assert_eq!((draws(&empty), empty.st.player(A).life), (0, 40));
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Cloud Raven");
    let mut s = Script::new(sc.build());
    cast(&mut s, true);
    let source = s.st.stack[0].id;
    s.cast("Test Cloud Echo")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert_eq!((draws(&s), s.st.player(A).life), (0, 40));
    s.pass_all();
    assert_eq!((draws(&s), s.st.player(A).life), (3, 46));
}
#[test]
fn arithmetic_uses_the_cast_count_of_modified_creatures() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, "Test Cloud Raven");
    sc.counters(bird, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let crab = s.find(B, Battlefield, "Test Cloud Crab").unwrap();
    s.cast("Test Cloud Shadow").target_object(crab);
    s.cast("Test Cloud Mist")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, crab).toughness, Some(4));
}
#[test]
fn independent_amounts_unbound_filters_and_other_multipliers_are_rejected() {
    for bad in [
        SPELL.replace("SVar$P/", "SVar$L/"),
        SPELL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        SPELL.replace("GreatestCardPower", "GreatestCardToughness"),
        SPELL.replace("Exile.2.0", "Exile.2.1"),
        SPELL.replace("ManaCost:2 G", "ManaCost:X G"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_copy_of_a_card_cast_from_exile_without_payment_has_its_own_measure() {
    let prism = "Name:Test Cloud Prism\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Store | TriggerDescription$ Text.\n\
    SVar:Store:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeNum$ 1 | ChangeType$ Instant.cmcLE2 | Imprint$ True\n\
    A:AB$ Play | Cost$ T | Valid$ Card.IsImprinted+ExiledWithSource | ValidZone$ Exile | CopyCard$ True | Amount$ All | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | SpellDescription$ Text.\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Leave | Static$ True\n\
    T:Mode$ ChangesZone | Origin$ Exile | Destination$ Any | ValidCard$ Card.IsImprinted+ExiledWithSource | Execute$ Gone | Static$ True\n\
    SVar:Leave:DB$ Cleanup | ClearImprinted$ True\nSVar:Gone:DB$ Pump | ForgetImprinted$ TriggeredCard\nOracle:Text.";
    let cheap = SPELL.replace("ManaCost:2 G", "ManaCost:1 G");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&cheap, BIRD, prism], &[]),
        916,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Cloud Prism", NAME]);
    sc.card(A, Battlefield, "Test Cloud Raven");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Prism").pass_all().pass_all();
    s.pick("imprint", |_, o| *o == OptionDesc::Accept);
    s.pick(
        "record",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==NAME),
    );
    s.activate("Test Cloud Prism").pay().pass_all();
    s.pick("copy", |_, o| *o == OptionDesc::Accept);
    s.pick(
        "cast copy",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==NAME),
    );
    assert!(s.st.object(s.st.stack[0].id).spell_copy);
    s.pass_all();
    assert_eq!((draws(&s), s.st.player(A).life), (3, 46));
}

#[test]
fn a_threshold_uses_the_subtype_count_at_cast_even_when_the_creature_leaves() {
    let test = "Name:Test Cloud Beam\nManaCost:0\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ N | SpellDescription$ Text.\n\
        SVar:N:Count$Compare Count GE1.4.2\nSVar:Count:Count$LastStateBattlefieldWithFallback Permanent.Bird+YouCtrl\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[test, BIRD, KILL, CRAB], &[]),
        916,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Cloud Beam", "Test Cloud Mist"]);
    let bird = sc.card(A, Battlefield, "Test Cloud Raven");
    let crab = sc.card(B, Battlefield, "Test Cloud Crab");
    let mut s = Script::new(sc.build());
    s.cast("Test Cloud Beam").target_object(crab);
    s.cast("Test Cloud Mist")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(crab).damage_marked, 4);
}
