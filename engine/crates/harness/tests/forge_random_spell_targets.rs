//! D-1752. See docs/rules-notes/d1752-random-spell-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tunnel Wind";
const WIND:&str="Name:Test Tunnel Wind
ManaCost:0
Types:Instant
A:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell.numTargets EQ1 | ValidTgts$ Card | TargetValidTargeting$ Permanent.inRealZoneBattlefield,Player | RememberTargets$ True | SubAbility$ Echo | SpellDescription$ Text.
SVar:Echo:DB$ CopySpellAbility | Defined$ Targeted | IgnoreFreeze$ True | RememberCopies$ True | SubAbility$ Aim
SVar:Aim:DB$ ChangeTargets | RandomTargetRestriction$ Player.Other,Permanent.YouDontCtrl,Card.!inRealZoneBattlefield | Defined$ Remembered | RandomTarget$ True | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const PAIR: &str = "Name:Test Comets
ManaCost:0
Types:Instant
A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SubAbility$ Next | SpellDescription$ Text.
SVar:Next:DB$ DealDamage | ValidTgts$ Player | NumDmg$ 2
Oracle:Text.";
const BOLT: &str = "Name:Test Red Flash\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Hail\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OWN: &str = "Name:Test Prune\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Destroy target creature you control.";
const REMOVE: &str = "Name:Test Prong\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EITHER: &str = "Name:Test Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent.nonLand+OppCtrl,Card.inZoneStack+OppCtrl | TgtZone$ Stack,Battlefield | Origin$ Battlefield,Stack | Destination$ Hand | SpellDescription$ Text.\nOracle:Return an opponent's target spell or nonland permanent to its owner's hand.";
const BLANK: &str = "Name:Test Dew\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Blue Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/4\nOracle:";
const OWL: &str =
    "Name:Test Snow Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/3\nK:Shroud\nOracle:Shroud";
const SHIELD: &str = "Name:Test Summer Veil\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const LENS:&str="Name:Test Tunnel Lens
ManaCost:2
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Extra
SVar:Extra:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";
fn scene(n: u8, seed: u64, bolt: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(
            &[
                WIND, PAIR, bolt, HIT, OWN, REMOVE, EITHER, BLANK, FOX, OWL, SHIELD, LENS,
            ],
            &[],
        ),
        seed,
    );
    for p in [A, B, C].into_iter().take(n as usize) {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn targets(s: &Script) -> Vec<Target> {
    s.st.stack
        .iter()
        .flat_map(|so| so.all_targets().copied())
        .collect()
}
#[test]
fn repeated_occurrences_are_randomized_independently_even_for_your_own_spell() {
    let mut different_slots = false;
    let mut different_copies = false;
    let mut kept = false;
    for seed in 0..12 {
        let mut sc = scene(3, seed, BOLT);
        sc.cards(A, Hand, &["Test Comets", NAME]);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, NAME).unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("single permanent or player") && words.contains("at random"),
            "{words}"
        );
        s.cast("Test Comets")
            .target_player(B)
            .target_player(B)
            .cast(NAME)
            .target("Test Comets");
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            let all = targets(g);
            assert_eq!(all.len(), 4);
            assert!(all.iter().all(|t| matches!(*t, Target::Player(B | C))));
            different_slots |= all[0] != all[1] || all[2] != all[3];
            different_copies |= all[..2] != all[2..];
            kept |= all.contains(&Target::Player(B));
            assert!(g.st.stack.iter().all(|so| so.controller == A));
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 2);
    }
    assert!(different_slots && different_copies && kept);
}
#[test]
fn reject_two_distinct_targets_no_targets_or_a_targeted_spell_on_the_stack() {
    for count in 0..=2 {
        let mut sc = scene(2, 1752, BOLT);
        sc.cards(A, Hand, &["Test Comets", "Test Dew"]);
        sc.card(B, Hand, "Test Tide");
        let wind = sc.card(B, Hand, NAME);
        let mut g = Script::new(sc.build());
        if count == 2 {
            g.cast("Test Comets")
                .target_player(A)
                .target_player(B)
                .pass();
        } else {
            g.cast("Test Dew").pass();
            if count == 1 {
                g.cast("Test Tide").target("Test Dew");
            }
        }
        assert!(!g.has(|_, o| *o == OptionDesc::CastSpell { card: wind }));
    }
}
#[test]
fn no_candidate_preserves_a_legal_player_or_an_illegal_creature() {
    for player in [true, false] {
        let mut sc = scene(2, 1752, BOLT);
        sc.card(A, Battlefield, "Test Summer Veil");
        let fox = sc.card(A, Battlefield, "Test Blue Fox");
        sc.card(B, Battlefield, "Test Blue Fox");
        sc.cards(A, Hand, &["Test Red Flash", "Test Prune"]);
        sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        let (spell, target) = if player {
            s.cast("Test Red Flash").target_player(B);
            ("Test Red Flash", Target::Player(B))
        } else {
            s.cast("Test Prune").target_object(fox);
            ("Test Prune", Target::Object(fox))
        };
        s.pass().cast(NAME).target(spell).pass_all();
        assert_eq!(targets(&s), [target, target]);
        assert!(s.st.stack.iter().all(|so| so.controller == B));
        s.pass_all().pass_all();
        assert_eq!(s.st.player(B).life, if player { 36 } else { 40 });
        assert!(s.st.still_there(fox));
    }
}
#[test]
fn new_targets_exclude_own_permanents_and_shroud_and_require_a_live_original_subject() {
    for left in [true, false] {
        let mut sc = scene(2, 1752, BOLT);
        let legal = sc.card(A, Battlefield, "Test Blue Fox");
        sc.card(A, Battlefield, "Test Snow Owl");
        let original = sc.card(B, Battlefield, "Test Blue Fox");
        sc.cards(A, Hand, &["Test Hail", "Test Prong"]);
        sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Hail")
            .target_object(original)
            .pass()
            .cast(NAME)
            .target("Test Hail");
        if left {
            s.pass()
                .cast("Test Prong")
                .target_object(original)
                .pass_all();
        }
        s.pass_all();
        if left {
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(s.st.stack[0].controller, A);
        } else {
            assert_eq!(targets(&s), [Target::Object(legal); 2]);
        }
    }
}
#[test]
fn a_legal_spell_target_is_included_in_the_reselection() {
    let mut sc = scene(2, 1752, BOLT);
    let fox = sc.card(B, Battlefield, "Test Blue Fox");
    sc.cards(A, Hand, &["Test Dew", "Test Tide"]);
    sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Dew");
    let blank = s.st.stack[0].id;
    s.cast("Test Tide")
        .target_object(fox)
        .pass()
        .cast(NAME)
        .target("Test Tide")
        .pass_all();
    assert_eq!(targets(&s), [Target::Object(blank); 2]);
    s.pass_all().pass_all();
    assert!(s.find(A, Hand, "Test Dew").is_some());
    assert!(s.st.still_there(fox));
}
#[test]
fn a_copy_prohibition_does_not_cancel_reselection_and_an_extra_copy_is_included() {
    let single=BOLT.replace("A:SP$","S:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\nA:SP$");
    for prohibited in [true, false] {
        let mut sc = scene(2, 1752, if prohibited { &single } else { BOLT });
        sc.card(A, Hand, "Test Red Flash");
        sc.card(B, Hand, NAME);
        sc.card(B, Battlefield, "Test Tunnel Lens");
        let mut s = Script::new(sc.build());
        s.cast("Test Red Flash")
            .target_player(B)
            .pass()
            .cast(NAME)
            .target("Test Red Flash")
            .pass_all();
        if !prohibited {
            assert_eq!(s.kind(), ChoiceKind::AdditionalCopyFirst);
            s.pick("base", |_, o| *o == OptionDesc::Decline);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.target_player(B);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
        assert_eq!(
            targets(&s),
            vec![Target::Player(A); if prohibited { 1 } else { 3 }]
        );
    }
}
#[test]
fn reject_narrow_whitelist_retargeting_during_copy_and_other_script_drift() {
    for bad in [
        WIND.replace(",Card.!inRealZoneBattlefield", ""),
        WIND.replace("RememberCopies$ True", "MayChooseTarget$ True"),
        WIND.replace("RandomTarget$ True", "RandomTarget$ False"),
        WIND.replace("Defined$ Remembered", "Defined$ Targeted"),
        WIND.replace("Spell.numTargets EQ1", "Spell"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
