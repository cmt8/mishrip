//! D-1148. Sunburst granted on casting a spell.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, mana::ManaType::Green, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Sun Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Next | SpellDescription$ Text.\n\
 SVar:Next:DB$ Effect | Triggers$ Wait\n\
 SVar:Wait:Mode$ SpellCast | ValidCard$ Artifact | ValidActivatingPlayer$ You | TriggerZones$ Command | OneOff$ True | Execute$ Shine | TriggerDescription$ Text.\n\
 SVar:Shine:DB$ Animate | Defined$ TriggeredCardLKICopy | Keywords$ Sunburst | Duration$ Permanent\nOracle:Text.";
const FORGE: &str = "Name:Test Sun Forge\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Artifact.Creature | ValidActivatingPlayer$ You | Execute$ Shine | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Shine:DB$ Animate | Keywords$ Sunburst | Defined$ TriggeredCardLKICopy | Duration$ Permanent\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Count | SVarCompare$ GE3 | Execute$ Hit | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Hit:DB$ DealDamage | Defined$ Opponent | NumDmg$ 4\nSVar:Count:Count$Valid Artifact.YouCtrl,Creature.YouCtrl$CardCounters.ALL\nOracle:Text.";
const SMALL: &str = "Name:Test Sun Pup\nManaCost:U G\nTypes:Artifact Creature Dog\nPT:2/2\nOracle:";
const PLAIN: &str = "Name:Test Sun Rock\nManaCost:U G\nTypes:Artifact\nOracle:";
const GO: &str = "Name:Test Sun Balm\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Sun Mist\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(body: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, FORGE, body, PLAIN, GO, STOP], &[]),
        1148,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Forest", "Island", "Forest", "Island"]);
    sc.cards(A, Hand, &["Test Sun Pup", "Test Sun Rock", "Test Sun Balm"]);
    sc.card(B, Hand, "Test Sun Mist");
    sc
}
fn count(s: &Script, name: &str, kind: C) -> u32 {
    s.st.object(s.find(A, Battlefield, name).unwrap())
        .counters_of(kind)
}
#[test]
fn the_next_artifact_spell_triggers_during_payment_and_only_once() {
    let mut sc = scene(SMALL);
    let lens = sc.card(A, Battlefield, "Test Sun Lens");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        words.contains("cast your next artifact spell this turn")
            && words.contains("that spell gains sunburst"),
        "{words}"
    );
    s.cast("Test Sun Pup").tap("Test Sun Lens", Green).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all().pass_all();
        assert_eq!(count(g, "Test Sun Pup", C::PlusOne), 2);
        g.cast("Test Sun Rock").pay().pass_all();
        assert_eq!(count(g, "Test Sun Rock", C::CHARGE), 0);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn spend_the_mana_elsewhere_and_still_give_the_next_noncreature_charge_counters() {
    let mut sc = scene(SMALL);
    sc.card(A, Battlefield, "Test Sun Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Sun Balm")
        .tap("Test Sun Lens", Green)
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Sun Rock").pay().pass_all().pass_all();
    assert_eq!(count(&s, "Test Sun Rock", C::CHARGE), 2);
}
#[test]
fn a_countered_spell_consumes_the_trigger_without_transferring_it() {
    let mut sc = scene(SMALL);
    sc.card(A, Battlefield, "Test Sun Lens");
    let mut s = Script::new(sc.build());
    s.cast("Test Sun Rock")
        .tap("Test Sun Lens", Green)
        .pay()
        .pass()
        .cast("Test Sun Mist")
        .target("Test Sun Rock")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Sun Pup").pay().pass_all();
    assert_eq!(count(&s, "Test Sun Pup", C::PlusOne), 0);
}
#[test]
fn a_direct_grant_stacks_with_printed_sunburst_and_counts_permanents_once() {
    for printed in [false, true] {
        let body = if printed {
            SMALL.replace("Oracle:", "K:Sunburst\nOracle:Sunburst")
        } else {
            SMALL.into()
        };
        let mut sc = scene(&body);
        sc.card(A, Battlefield, "Test Sun Forge");
        let mut s = Script::new(sc.build());
        s.cast("Test Sun Rock").pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all()
            .cast("Test Sun Pup")
            .pay()
            .pass_all()
            .pass_all();
        if printed {
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(
            count(&s, "Test Sun Pup", C::PlusOne),
            if printed { 4 } else { 2 }
        );
        for _ in 0..25 {
            if s.st.turn.step == Step::End {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(Vec::new()))
                }
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(printed));
        if printed {
            s.pass_all();
        }
        assert_eq!(s.st.player(B).life, if printed { 36 } else { 40 });
    }
}
#[test]
fn reject_other_durations_and_trigger_references() {
    for bad in [
        LENS.replace("OneOff$ True", "OneOff$ False"),
        LENS.replace("ValidCard$ Artifact", "ValidCard$ Creature"),
        LENS.replace("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        LENS.replace("TriggeredCardLKICopy", "Self"),
        FORGE.replace("Keywords$ Sunburst", "Keywords$ Sunburst & Haste"),
        FORGE.replace("TriggeredCardLKICopy", "Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
