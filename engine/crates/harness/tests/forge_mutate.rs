//! D-1421. Cast with an owner-relative target and resolve either way.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Vigilance\nOracle:Vigilance";
const HUMAN: &str = "Name:Test Snow Guide\nManaCost:1\nTypes:Creature Human Scout\nPT:1/2\nOracle:";
const SHROUD: &str =
    "Name:Test Snow Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nK:Shroud\nOracle:Shroud";
const CHANGER: &str = "Name:Test Snow Sprite\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const GIANT: &str = "Name:Test Snow Giant\nManaCost:3\nTypes:Creature Giant\nPT:5/3\n\
K:Mutate:1\nK:Reach\nK:etbCounter:P1P1:1\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 3 | Defined$ You\nOracle:Text.";
const ELK: &str = "Name:Test Snow Elk\nManaCost:4\nTypes:Creature Elk\nPT:3/5\nK:Mutate:1\nK:Trample\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Destroy | ValidTgts$ Artifact.OppCtrl,Enchantment.OppCtrl\nOracle:Text.";
const BIRD: &str = "Name:Test Snow Bird\nManaCost:2\nTypes:Creature Bird\nPT:3/2\nK:Mutate:1\nK:Flash\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Reward | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Reward:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const ROT: &str = "Name:Test Snow Rot\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Snow Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const DENY: &str = "Name:Test Snow Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const IDOL: &str = "Name:Test Snow Idol\nManaCost:2\nTypes:Artifact\nOracle:";
const SWAP: &str = "Name:Test Snow Drift\nManaCost:0\nTypes:Instant\n\
A:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Aim\n\
SVar:Aim:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const HOST: &str = "Test Snow Fox";
const NAME: &str = "Test Snow Giant";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                FOX, HUMAN, SHROUD, CHANGER, GIANT, ELK, BIRD, ROT, ECHO, DENY, IDOL, SWAP,
            ],
            &[],
        ),
        1421,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc
}
fn place(s: &mut Script, id: ObjectId, above: bool) {
    let spell = s.st.stack.last().unwrap().id;
    assert_eq!(s.kind(), ChoiceKind::Mutate { object: id, spell });
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("place mutation", |_, o| *o == OptionDesc::Mutate { above });
    assert_eq!(s.count(|e|matches!(e,Event::Mutated{object,spell:i,above:x} if (*object,*i,*x)==(id,spell,above))),1);
    assert!(!s.st.objects.contains_key(&spell));
}
#[test]
fn normal_cast_has_no_target_and_includes_the_entry_replacement() {
    let mut sc = scene();
    sc.card(B, Battlefield, HOST);
    sc.cards(
        A,
        Battlefield,
        &["Test Snow Guide", "Test Snow Cat", "Test Snow Sprite"],
    );
    let card = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Mutate {1}") && text.contains("Whenever this creature mutates"),
        "{text}"
    );
    assert!(!s.can_cast_with(NAME));
    s.cast(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Mutated { .. })), 0);
}
#[test]
fn the_target_owner_need_not_be_its_controller_and_the_controller_gets_the_trigger() {
    for above in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, HOST);
        sc.st.objects.get_mut(&id).unwrap().controller = B;
        let wrong = sc.card(B, Battlefield, HOST);
        sc.st.objects.get_mut(&wrong).unwrap().controller = A;
        sc.cards(
            A,
            Battlefield,
            &["Test Snow Guide", "Test Snow Cat", "Test Snow Sprite"],
        );
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(id)
            }]
        );
        s.target_object(id).pay().pass_all();
        place(&mut s, id, above);
        let c = chars(&s.st, id);
        assert_eq!(c.controller, B);
        assert!(c.has(Keyword::Reach) && c.has(Keyword::Vigilance));
        assert_eq!(c.power, Some(if above { 5 } else { 2 }));
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, B);
        s.pass_all();
        assert_eq!((s.st.player(A).life, s.st.player(B).life), (40, 43));
    }
}
#[test]
fn illegal_target_enters_normally_but_a_countered_spell_does_not() {
    for counter in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, HOST);
        sc.cards(A, Hand, &[NAME, "Test Snow Denial", "Test Snow Rot"]);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).target_object(id).pay();
        let spell = s.st.stack[0].id;
        if counter {
            s.cast("Test Snow Denial").target_object(spell);
        } else {
            s.cast("Test Snow Rot").target_object(id);
        }
        s.pay().pass_all();
        if counter {
            assert!(s.find(A, Graveyard, NAME).is_some());
            assert!(s.st.still_there(id));
        } else {
            s.pass_all();
            let new = s.find(A, Battlefield, NAME).unwrap();
            assert_ne!(new, id);
            assert_eq!(s.st.object(new).counters_of(CounterKind::PlusOne), 1);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Mutated { .. })), 0);
    }
}
#[test]
fn new_ability_targets_an_opposing_permanent_even_when_the_spell_goes_under() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, HOST);
    let idol = sc.card(B, Battlefield, "Test Snow Idol");
    sc.card(A, Battlefield, "Test Snow Idol");
    sc.card(A, Hand, "Test Snow Elk");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Snow Elk")
        .target_object(id)
        .pay()
        .pass_all();
    place(&mut s, id, false);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(idol)
        }]
    );
    s.target_object(idol).pass_all();
    assert!(s.find(B, Graveyard, "Test Snow Idol").is_some());
    assert!(chars(&s.st, id).has(Keyword::Trample));
}
#[test]
fn flash_mutation_grants_the_attacker_a_combat_damage_trigger() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    let id = sc.card(A, Battlefield, HOST);
    sc.cards(A, Hand, &["Test Snow Bird", NAME]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    assert!(!s.can_cast_with(NAME));
    s.cast_with("Test Snow Bird")
        .target_object(id)
        .pay()
        .pass_all();
    place(&mut s, id, true);
    assert!(s.st.stack.is_empty());
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
}
#[test]
fn a_copy_is_a_token_component_and_the_second_merge_triggers_both_abilities() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, HOST);
    sc.cards(A, Hand, &[NAME, "Test Snow Echo"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(id).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Snow Echo")
        .target_object(spell)
        .pay()
        .pass_all();
    s.pass_all();
    place(&mut s, id, true);
    assert!(s.st.object(id).is_token);
    s.pass_all().pass_all();
    place(&mut s, id, true);
    assert!(!s.st.object(id).is_token);
    assert_eq!(s.st.object(id).merged.len(), 2);
    assert!(s.st.object(id).merged[0].is_token);
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 49);
}
#[test]
fn taking_the_spell_changes_the_placement_chooser_but_not_the_permitted_targets() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, HOST);
    let next = sc.card(A, Battlefield, HOST);
    let wrong = sc.card(B, Battlefield, HOST);
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Snow Drift");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(first).pay().pass();
    let spell = s.st.stack[0].id;
    s.cast("Test Snow Drift")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.kind(),
        ChoiceKind::NewTarget {
            object: spell,
            slot: 0
        }
    );
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(wrong)
    }));
    s.target_object(next).pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.kind(),
        ChoiceKind::Mutate {
            object: next,
            spell
        }
    );
    s.pick("under", |_, o| *o == OptionDesc::Mutate { above: false });
    assert!(s.st.object(first).merged.is_empty());
    assert_eq!(s.st.object(next).merged.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn reject_unimplemented_price_shapes_and_wrong_trigger_subject() {
    for bad in [
        GIANT.replace("Creature Giant", "Artifact"),
        GIANT.replace("Mutate:1", "Mutate:X"),
        GIANT.replace("Mutate:1", "Mutate:1:Extra"),
        GIANT.replace("Mutate:1", "Mutate:Sac<1/Creature>"),
        GIANT.replace("Card.Self", "Creature.OppCtrl"),
        GIANT.replace("Card.Self", "Card.Self | TriggerZones$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1853. Two permanent cards enter a single graveyard after
// one permanent dies. The owner descends twice.
#[test]
fn cr_700_11_merged_permanent_counts_each_actual_card() {
    for above in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, HOST);
        sc.cards(A, Hand, &[NAME, "Test Snow Rot"]);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).target_object(id).pay().pass_all();
        place(&mut s, id, above);
        s.pass_all()
            .cast("Test Snow Rot")
            .target_object(id)
            .pay()
            .pass_all();
        s.respond(Response::Order(vec![0, 1]));
        assert!(s.find(A, Graveyard, HOST).is_some());
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.player(A).descents_this_turn(), 2);
    }
}
