//! D-1371. See docs/rules-notes/d1371-copy-each-target.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH:&str="Name:Test Banner Elf
ManaCost:1
Types:Creature Elf
PT:2/6
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | IsSingleTarget$ True | TargetsValid$ Card.Self | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Controller$ You | CopyForEachCanTarget$ Creature.YouCtrl
Oracle:Text.";
const ELF: &str = "Name:Test Low Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/6\nOracle:";
const RAT: &str = "Name:Test High Rat\nManaCost:0\nTypes:Creature Rat\nPT:2/6\nOracle:";
const WARD: &str = "Name:Test Wary Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/6\nK:Protection:Spell:spells\nOracle:Protection from spells";
const CLOAK: &str =
    "Name:Test Quiet Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/6\nK:Shroud\nOracle:Shroud";
const ONE: &str = "Name:Test Splinter\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Double Splinter\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ DealDamage | ValidTgts$ Creature.Elf | NumDmg$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Interrupt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Turn Aside\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell.singleTarget | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PRISM:&str="Name:Test Extra Lens
ManaCost:1
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Plus
SVar:Plus:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[watch, ELF, RAT, WARD, CLOAK, ONE, TWO, STOP, SHIFT, PRISM],
            &[],
        ),
        1371,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Splinter",
            "Test Double Splinter",
            "Test Interrupt",
            "Test Turn Aside",
        ],
    );
    sc
}
fn targets(s: &Script) -> Vec<Vec<Target>> {
    s.st.stack
        .iter()
        .map(|so| so.all_targets().copied().collect())
        .collect()
}
fn one(id: ObjectId) -> Vec<Target> {
    vec![Target::Object(id)]
}
#[test]
fn cr_707_10d_all_occurrences_must_accept_the_same_target_even_after_countering() {
    for countered in [false, true] {
        let mut sc = scene(WATCH);
        let watcher = sc.card(A, Battlefield, "Test Banner Elf");
        let first = sc.card(A, Battlefield, "Test Low Elf");
        let second = sc.card(A, Battlefield, "Test Low Elf");
        for name in ["Test High Rat", "Test Wary Elf", "Test Quiet Rat"] {
            sc.card(A, Battlefield, name);
        }
        sc.card(B, Battlefield, "Test Low Elf");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(watcher)).join(" ").to_lowercase();
        assert!(
            text.contains("each other creature you control") && text.contains("each copy targets"),
            "{text}"
        );
        s.cast("Test Double Splinter")
            .target_object(watcher)
            .target_object(watcher);
        assert_eq!(s.st.stack.len(), 2);
        if countered {
            let original = s.st.stack[0].id;
            s.cast("Test Interrupt").target_object(original).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderCopies);
        assert_eq!(
            s.options(),
            &[
                OptionDesc::Card { card: first },
                OptionDesc::Card { card: second }
            ]
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Order(vec![1, 0]));
            let n = usize::from(!countered);
            assert_eq!(g.st.stack.len(), n + 2);
            assert_eq!(targets(g)[n], vec![Target::Object(second); 2]);
            assert_eq!(targets(g)[n + 1], vec![Target::Object(first); 2]);
            assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 2);
            assert_eq!(g.count(|e| matches!(e, Event::TargetsChanged { .. })), 0);
            g.pass_all();
            assert_eq!(g.st.object(first).damage_marked, 3);
            assert_eq!(g.st.object(second).damage_marked, 0);
            g.pass_all();
            assert_eq!(g.st.object(second).damage_marked, 3);
            assert_eq!(g.st.object(watcher).damage_marked, 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_115_9c_two_distinct_targets_do_not_trigger() {
    let mut sc = scene(WATCH);
    let watcher = sc.card(A, Battlefield, "Test Banner Elf");
    let other = sc.card(A, Battlefield, "Test Low Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Double Splinter")
        .target_object(other)
        .target_object(watcher);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(other).damage_marked, 1);
}
#[test]
fn cr_601_2i_redirection_does_not_change_which_permanent_is_excluded() {
    let mut sc=scene(&WATCH.replace("ValidActivatingPlayer$ You","ValidActivatingPlayer$ Player").replace("Card.Self","Elf.inZoneBattlefield").replace("Controller$ You | CopyForEachCanTarget$ Creature.YouCtrl","Controller$ TriggeredSpellAbilityController | CopyForEachCanTarget$ Elf.inZoneBattlefield"));
    sc.card(B, Battlefield, "Test Banner Elf");
    let initial = sc.card(C, Battlefield, "Test Low Elf");
    let now = sc.card(A, Battlefield, "Test Low Elf");
    sc.card(A, Battlefield, "Test High Rat");
    let mut s = Script::new(sc.build());
    s.cast("Test Splinter").target_object(initial);
    let spell = s.st.stack[0].id;
    s.cast("Test Turn Aside")
        .target_object(spell)
        .pass_all()
        .target_object(now)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderCopies);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Card { card: now }));
    assert!(!s.options().contains(&OptionDesc::Card { card: initial }));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 3);
    assert!(s.st.stack.iter().all(|so| so.controller == A));
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.object(initial).damage_marked, 0);
    assert_eq!(s.st.object(now).damage_marked, 2);
}
#[test]
fn cr_707_10d_caster_filters_and_orders_even_for_an_opponents_trigger() {
    let mut sc=scene(&WATCH.replace("ValidActivatingPlayer$ You | ","").replace("Controller$ You | CopyForEachCanTarget$ Creature.YouCtrl","Controller$ TriggeredActivator | CopyForEachCanTarget$ Creature.ControlledBy TriggeredActivator"));
    let watcher = sc.card(B, Battlefield, "Test Banner Elf");
    sc.card(B, Battlefield, "Test High Rat");
    let first = sc.card(A, Battlefield, "Test Low Elf");
    let second = sc.card(A, Battlefield, "Test High Rat");
    sc.card(A, Battlefield, "Test Extra Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Splinter").target_object(watcher);
    assert_eq!(s.st.stack.last().unwrap().controller, B);
    s.pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::OrderCopies);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::AdditionalCopyFirst);
    s.pick("fixed", |_, o| *o == OptionDesc::Decline)
        .pick("additional", |_, o| *o == OptionDesc::Accept)
        .target_player(C);
    assert_eq!(
        targets(&s),
        [
            one(watcher),
            one(first),
            vec![Target::Player(C)],
            one(second)
        ]
    );
    assert!(s.st.stack.iter().all(|so| so.controller == A));
}
#[test]
fn zero_eligible_objects_means_no_event_even_with_an_additional_copy() {
    let mut sc = scene(WATCH);
    let watcher = sc.card(A, Battlefield, "Test Banner Elf");
    sc.card(A, Battlefield, "Test Extra Lens");
    sc.card(B, Battlefield, "Test Low Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Splinter").target_object(watcher).pass_all();
    assert_eq!(targets(&s), [one(watcher)]);
}
#[test]
fn ambiguous_target_groups_are_not_silently_copied() {
    for bad in [
        WATCH.replace("IsSingleTarget$ True | ", ""),
        WATCH.replace("Card.Self", "Player"),
        WATCH.replace("Controller$ You", "Controller$ Opponent"),
        WATCH.replace("Controller$ You", "Controller$ You | ChooseOnlyOne$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2209. A specified target on the copy differs from asking which
// creatures the original spell could target.
const THIEF:&str="Name:Test Banner Elf
ManaCost:1
Types:Creature Elf
PT:2/6
T:Mode$ SpellCast | TriggerZones$ Battlefield | IsSingleTarget$ True | TargetsValid$ Creature.Other+inZoneBattlefield | Execute$ Echo | OptionalDecider$ You
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | DefinedTarget$ Self
Oracle:Text.";

#[test]
fn cr_707_10e_each_occurrence_changes_and_the_original_can_be_countered() {
    for (stop, accept) in [(false, true), (true, true), (false, false)] {
        let mut sc = scene(THIEF);
        let watcher = sc.card(B, Battlefield, "Test Banner Elf");
        let first = sc.card(A, Battlefield, "Test Low Elf");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(watcher)).join(" ").to_lowercase();
        assert!(
            words.contains("you may copy that spell") && words.contains("the copy targets this"),
            "{words}"
        );
        s.cast("Test Double Splinter")
            .target_object(first)
            .target_object(first)
            .pay();
        assert_eq!(s.st.stack.len(), 2);
        if stop {
            let original = s.st.stack[0].id;
            s.cast("Test Interrupt")
                .target_object(original)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.who(), B);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let response = if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("copy", |_, o| *o == response);
            assert_eq!(g.st.stack.len(), usize::from(accept) + usize::from(!stop));
            if accept {
                assert_eq!(targets(g).last(), Some(&vec![Target::Object(watcher); 2]));
                assert_eq!(g.st.stack.last().unwrap().controller, B);
                g.pass_all();
            }
            if !stop {
                g.pass_all();
            }
            assert_eq!(
                g.st.object(watcher).damage_marked,
                if accept { 3 } else { 0 }
            );
            assert_eq!(g.st.object(first).damage_marked, if stop { 0 } else { 3 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_707_10e_source_must_be_legal_for_every_occurrence() {
    for (raw, triggered) in [
        (THIEF.replace("Creature Elf", "Creature Rat"), true),
        (THIEF.replace("PT:2/6", "PT:2/6\nK:Shroud"), true),
        (THIEF.to_owned(), false),
    ] {
        let mut sc = scene(&raw);
        let watcher = sc.card(B, Battlefield, "Test Banner Elf");
        let first = sc.card(A, Battlefield, "Test Low Elf");
        let mut s = Script::new(sc.build());
        s.cast("Test Double Splinter")
            .target_object(first)
            .target_object(if triggered { first } else { watcher })
            .pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(triggered));
        if triggered {
            s.pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
    }
    let mut sc = scene(THIEF);
    let watcher = sc.card(B, Battlefield, "Test Banner Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Splinter").target_object(watcher).pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn cr_707_10f_the_copier_can_enchant_their_own_creature() {
    let aura = "Name:Test Copper Cloak\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[THIEF, aura, ELF], &[]),
        2209,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Copper Cloak");
    let first = sc.card(A, Battlefield, "Test Low Elf");
    let watcher = sc.card(B, Battlefield, "Test Banner Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Cloak")
        .target_object(first)
        .pay()
        .pass_all();
    assert_eq!(s.who(), B);
    s.pick("copy", |_, o| *o == OptionDesc::Accept)
        .pass_all()
        .pass_all();
    for (p, host) in [(A, first), (B, watcher)] {
        let aura = s.find(p, Battlefield, "Test Copper Cloak").unwrap();
        let o = s.st.object(aura);
        assert_eq!(o.attached_to, Some(host));
        assert_eq!(o.is_token, p == B);
        assert_eq!(o.owner, p);
    }
}

#[test]
fn specified_copy_targets_require_a_matching_cast_trigger() {
    for bad in [
        THIEF.replace("IsSingleTarget$ True | ", ""),
        THIEF.replace("Creature.Other+inZoneBattlefield", "Card.Self"),
        THIEF.replace("DefinedTarget$ Self", "DefinedTarget$ You"),
        THIEF.replace(
            "DefinedTarget$ Self",
            "DefinedTarget$ Self | MayChooseTarget$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
