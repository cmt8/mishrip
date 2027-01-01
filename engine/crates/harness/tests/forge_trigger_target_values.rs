//! CR 202.3e, 603.3d, 608.2b,h. See docs/rules-notes/d2195-trigger-target-values.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Grove Scribe
ManaCost:3
Types:Creature Elf
PT:1/2
T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Find | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.cmcEQX+YouOwn
SVar:X:TriggeredSpellAbility$CardManaCostLKI
Oracle:Whenever you cast a noncreature spell, you may return target creature card with mana value equal to that spell's mana value from your graveyard to your hand. Do this only once each turn.";
const ENTER:&str="Name:Test Grove Guide
ManaCost:4
Types:Creature Elf
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self,Creature.Other+YouCtrl | Execute$ Back | TriggerDescription$ Text.
SVar:Back:DB$ ChangeZone | ValidTgts$ Creature.YouCtrl+cmcLTX | TargetMin$ 0 | TargetMax$ 1 | Origin$ Battlefield | Destination$ Hand
SVar:X:TriggeredCard$CardManaCost
Oracle:Whenever this creature or another creature you control enters, return up to one target creature you control with lesser mana value to its owner's hand.";
const SMALL: &str = "Name:Test Grove Scout\nManaCost:2\nTypes:Creature Elf\nPT:1/2\nOracle:";
const MIRROR: &str = "Name:Test Grove Mirror\nManaCost:3\nTypes:Creature Shapeshifter\nPT:3/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RIVER: &str = "Name:Test Grove Stream\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const HUSH: &str = "Name:Test Grove Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";
const KILL: &str = "Name:Test Grove Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Grove Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const VARIABLE: &str = "Name:Test Grove Vine\nManaCost:X\nTypes:Creature Plant\nPT:1/1\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:This creature enters with X +1/+1 counters on it.";

fn scene(watcher: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[watcher, SMALL, MIRROR, RIVER, HUSH, KILL, BAN, VARIABLE],
            &[],
        ),
        2195,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc
}

#[test]
fn exact_spell_value_includes_x_and_survives_countering_the_spell() {
    let mut sc = scene(SPELL);
    sc.card(A, Battlefield, "Test Grove Scribe");
    sc.card(A, Graveyard, "Test Grove Mirror");
    let scout = sc.card(A, Graveyard, "Test Grove Scout");
    sc.card(B, Graveyard, "Test Grove Scout");
    sc.card(A, Hand, "Test Grove Stream");
    sc.card(B, Hand, "Test Grove Hush");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Stream").x(2).pay();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(scout)
        }]
    );
    let spell = s.st.stack[0].id;
    s.target_object(scout)
        .pass()
        .cast("Test Grove Hush")
        .target_object(spell)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::MayAbility);
        g.pick("return", |_, o| *o == OptionDesc::Accept);
        assert!(g.find(A, Hand, "Test Grove Scout").is_some());
        assert_eq!(g.st.actions_taken_this_turn.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn declining_the_action_keeps_a_second_cast_eligible() {
    let mut sc = scene(SPELL);
    sc.card(A, Battlefield, "Test Grove Scribe");
    sc.cards(A, Graveyard, &["Test Grove Scout", "Test Grove Scout"]);
    sc.cards(A, Hand, &["Test Grove Stream"; 3]);
    let mut s = Script::new(sc.build());
    for choice in [OptionDesc::Decline, OptionDesc::Accept] {
        s.cast("Test Grove Stream")
            .x(2)
            .pay()
            .target("Test Grove Scout")
            .pass_all();
        s.pick("return?", |_, o| *o == choice).pass_all();
    }
    s.cast("Test Grove Stream").x(2).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn a_missing_graveyard_target_uses_no_action_and_x_off_stack_is_zero() {
    let mut sc = scene(SPELL);
    sc.card(A, Battlefield, "Test Grove Scribe");
    let scout = sc.card(A, Graveyard, "Test Grove Scout");
    let vine = sc.card(A, Graveyard, "Test Grove Vine");
    sc.cards(A, Hand, &["Test Grove Stream"; 3]);
    sc.card(B, Hand, "Test Grove Mist");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Stream")
        .x(2)
        .pay()
        .target_object(scout)
        .pass()
        .cast("Test Grove Mist")
        .target_object(scout)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.st.actions_taken_this_turn.is_empty());
    s.cast("Test Grove Stream").x(1).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Grove Stream").x(0).pay();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(vine)
        }]
    );
}

#[test]
fn a_target_copying_the_entrant_no_longer_has_lesser_value() {
    let mut sc = scene(ENTER);
    let mirror = sc.card(A, Battlefield, "Test Grove Mirror");
    sc.card(A, Hand, "Test Grove Guide");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Guide")
        .pay()
        .pass_all()
        .target_object(mirror)
        .activate("Test Grove Mirror")
        .target("Test Grove Guide")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.still_there(mirror));
    assert!(s.st.stack.is_empty());
}

#[test]
fn compare_against_the_actual_entrant_now_or_as_it_last_existed() {
    for (copy, leave) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut sc = scene(ENTER);
        sc.card(A, Battlefield, "Test Grove Guide");
        let scout = sc.card(A, Battlefield, "Test Grove Scout");
        sc.card(A, Battlefield, "Test Grove Mirror");
        sc.card(B, Battlefield, "Test Grove Scout");
        sc.cards(A, Hand, &["Test Grove Mirror", "Test Grove Burst"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Grove Mirror").pay().pass_all();
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(scout)
            }]
        );
        let entrant = s.st.stack[0].subject.unwrap();
        s.target_object(scout);
        if copy {
            s.pick(
                "copy",
                |_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==entrant),
            )
            .target_object(scout)
            .pay()
            .pass_all();
        }
        if leave {
            s.cast("Test Grove Burst")
                .target_object(entrant)
                .pay()
                .pass_all();
        }
        let mut reloaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut reloaded] {
            g.pass_all();
            assert_eq!(g.st.still_there(scout), copy);
        }
        assert_eq!(s.st.state_hash(), reloaded.st.state_hash());
    }
}

#[test]
fn the_source_entrance_also_allows_zero_targets() {
    let mut sc = scene(ENTER);
    sc.card(A, Hand, "Test Grove Guide");
    let scout = sc.card(A, Battlefield, "Test Grove Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Guide")
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert!(s.st.still_there(scout));
}

#[test]
fn an_unrelated_event_cannot_supply_the_comparison() {
    for unsupported in [
        SPELL.replace(
            "TriggeredSpellAbility$CardManaCostLKI",
            "TriggeredCard$CardManaCost",
        ),
        ENTER.replace(
            "TriggeredCard$CardManaCost",
            "TriggeredSpellAbility$CardManaCostLKI",
        ),
        ENTER.replace("cmcLTX", "cmcLTX+nonLegendary"),
    ] {
        assert!(!forge_test_blockers(&unsupported).is_empty());
    }
}
