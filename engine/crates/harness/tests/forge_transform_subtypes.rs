//! D-1194. See docs/rules-notes/d1194-transform-subtypes.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Oak Mist
ManaCost:0
Types:Instant
A:SP$ SetState | Defined$ Valid Permanent.Elf | Mode$ Transform | SubAbility$ Haze | SpellDescription$ Text.
SVar:Haze:DB$ Effect | ReplacementEffects$ Guard
SVar:Guard:Event$ DamageDone | Prevent$ True | IsCombat$ True | ActiveZones$ Command | ValidSource$ Creature.nonWerewolf+nonWolf | Description$ Text.
Oracle:Transform all Elves. Prevent all combat damage that would be dealt this turn by creatures other than Werewolves and Wolves.";
const CHANGE: &str = "Name:Test Oak Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nAlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Oak Howler\nManaCost:no cost\nTypes:Creature Wolf\nPT:3/3\nOracle:";
const RELIC: &str = "Name:Test Oak Root\nManaCost:1\nTypes:Kindred Artifact Elf\nAlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Oak Banner\nManaCost:no cost\nTypes:Artifact\nOracle:";
const DAY: &str = "Name:Test Oak Herald\nManaCost:1\nTypes:Creature Elf\nPT:1/3\nK:Daybound\nAlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\nName:Test Oak Night\nManaCost:no cost\nTypes:Creature Werewolf\nPT:4/3\nK:Nightbound\nOracle:Nightbound";
const BODY: &str = "Name:Test Runner\nManaCost:1\nTypes:Creature Elf\nPT:2/2\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(body: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, CHANGE, RELIC, DAY, body], &[]),
        1194,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Hand, "Test Oak Mist");
    sc
}
#[test]
fn transform_all_eligible_permanents_even_kindred_but_never_a_bound_face() {
    let mut sc = scene(BODY);
    let own = sc.card(A, Battlefield, "Test Oak Elf");
    sc.counters(own, CounterKind::PlusOne, 1);
    let other = sc.card(B, Battlefield, "Test Oak Elf");
    let banner = sc.card(B, Battlefield, "Test Oak Root");
    let single = sc.card(B, Battlefield, "Test Runner");
    let bound = sc.card(A, Battlefield, "Test Oak Herald");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Oak Mist").unwrap())).join(" ");
    assert!(
        text.contains("Transform all Elves") && text.contains("combat damage"),
        "{text}"
    );
    s.cast("Test Oak Mist");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        for id in [own, other, banner] {
            assert_eq!(g.st.object(id).face, 1);
        }
        for id in [single, bound] {
            assert_eq!(g.st.object(id).face, 0);
        }
        assert_eq!(g.st.object(own).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn prevent_only_combat_damage_from_creatures_that_lack_both_excluded_types() {
    for (kind, changed, loss) in [
        ("Elf", false, 0),
        ("Wolf", false, 2),
        ("Werewolf", false, 2),
        ("Elf Wolf", false, 2),
        ("Beast", false, 0),
        ("Elf", true, 3),
    ] {
        let mut sc = scene(&BODY.replace("Creature Elf", &format!("Creature {kind}")));
        let id = sc.card(
            A,
            Battlefield,
            if changed {
                "Test Oak Elf"
            } else {
                "Test Runner"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Oak Mist").pass_all();
        if !changed {
            s.activate("Test Runner").target_player(B).pass_all();
            assert_eq!(s.st.player(B).life, 19);
        }
        let before = s.st.player(B).life;
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        for _ in 0..30 {
            if s.st.turn.step == Step::EndOfCombat {
                break;
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass();
        }
        assert_eq!(s.st.turn.step, Step::EndOfCombat);
        assert_eq!(before - s.st.player(B).life, loss, "{kind}");
    }
}
#[test]
fn reject_unverified_narrower_subjects_and_optional_groups() {
    for bad in [
        SPELL.replace("Permanent.Elf", "Creature.Elf"),
        SPELL.replace("Permanent.Elf", "Permanent.Elf+YouCtrl"),
        SPELL.replace("Permanent.Elf", "Permanent.Missing"),
        SPELL.replace("Mode$ Transform", "Mode$ Transform | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
