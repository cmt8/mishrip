//! D-2726. See docs/rules-notes/d2726-copy-marked-creatures.md.
use card_model::{CounterKind, CounterName, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CAPTAIN: &str = "Test Echo Caller";
const BEAR: &str = "Test Echo Bear";
const FOX: &str = "Test Echo Fox";
const SOURCE:&str="Name:Test Echo Caller
ManaCost:3
Types:Creature Shaman
PT:1/4
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.
SVar:Mark:DB$ ChangeZone | ValidTgts$ Creature.Bear+YouCtrl | TargetMin$ 0 | TargetMax$ 1 | TgtPrompt$ Pick | Origin$ Graveyard | Destination$ Exile | WithCountersType$ INK | SubAbility$ Copy
SVar:Copy:DB$ CopyPermanent | Defined$ ValidExile Card.Creature+YouOwn+counters_GE1_INK | TokenTapped$ True | TokenAttacking$ True | AtEOT$ ExileCombat
Oracle:On attack, exile up to one target Bear creature card from your graveyard with an ink counter. Make copies for each creature card you own in exile with an ink counter. Exile the tokens at end of combat.";
const MODEL: &str = "Name:Test Echo Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/4\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const OTHER: &str = "Name:Test Echo Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const DOUBLE: &str = "Name:Test Echo Bell\nManaCost:3\nTypes:Enchantment\nR:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const REMOVE: &str = "Name:Test Echo Theft\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Echo Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn ink() -> CounterKind {
    CounterKind::Named(CounterName::new("ink").unwrap())
}
fn attack(doubled: bool, model: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, model, OTHER, DOUBLE, REMOVE, KILL], &[]),
        2726,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, CAPTAIN);
    sc.cards(A, Hand, &["Test Echo Theft", "Test Echo Fall"]);
    let target = sc.card(A, Graveyard, BEAR);
    sc.card(B, Graveyard, BEAR);
    sc.card(A, Graveyard, FOX);
    let marked = sc.card(A, Exile, FOX);
    sc.counters(marked, ink(), 3);
    let theirs = sc.card(B, Exile, BEAR);
    sc.counters(theirs, ink(), 1);
    let noncreature = sc.card(A, Exile, "Forest");
    sc.counters(noncreature, ink(), 1);
    let hidden = sc.card(A, Exile, BEAR);
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Exiled);
    sc.counters(hidden, ink(), 1);
    sc.card(A, Exile, BEAR);
    if doubled {
        sc.card(A, Battlefield, "Test Echo Bell");
    }
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.options().len(), 1);
    (s, attacker, target)
}

fn defend(s: &mut Script, p: PlayerId) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    s.pick(
        "defender",
        |_, o| matches!(o,OptionDesc::Attack{defender,..}if *defender==p),
    );
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
fn end(s: &mut Script) {
    for _ in 0..18 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    s.pass_all();
    assert!(copies(s).is_empty());
}

#[test]
fn copy_the_new_and_prior_models_then_exile_all_actual_tokens() {
    for doubled in [false, true] {
        let (mut s, chief, target) = attack(doubled, MODEL);
        let text = rules_text(s.st.card_def(chief)).join(" ");
        assert!(
            text.contains("for each creature card you own in exile")
                && text.contains("attacking")
                && text.contains("exile those tokens"),
            "{text}"
        );
        s.target_object(target).pass_all();
        defend(&mut s, C);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let count = if doubled { 4 } else { 2 };
            for n in 1..count {
                defend(g, if n % 2 == 0 { C } else { B });
            }
            let tokens = copies(g);
            assert_eq!(tokens.len(), count);
            assert!(g.st.stack.is_empty());
            for name in [FOX, BEAR] {
                assert_eq!(
                    tokens.iter().filter(|&&id| g.name(id) == name).count(),
                    count / 2
                );
            }
            for &id in &tokens {
                let o = g.st.object(id);
                assert!(o.tapped);
                assert_eq!(o.counters_of(ink()), 0);
            }
            assert_eq!(g.st.delayed.len(), 1);
            assert_eq!(g.st.delayed[0].objects.len(), count);
            let combat = g.st.combat.as_ref().unwrap();
            assert_eq!(combat.attackers.len(), count + 1);
            assert_eq!(
                combat.attackers.iter().filter(|a| a.defender == C).count(),
                count / 2
            );
            end(g);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn zero_targets_and_a_lost_source_still_use_the_existing_group() {
    let (mut s, chief, target) = attack(false, MODEL);
    s.respond(Response::Pick(vec![]))
        .cast("Test Echo Fall")
        .target_object(chief)
        .pass_all()
        .pass_all();
    defend(&mut s, C);
    assert_eq!(s.st.object(target).zone, Graveyard);
    let tokens = copies(&s);
    assert_eq!(tokens.len(), 1);
    assert_eq!(s.name(tokens[0]), FOX);
    end(&mut s);
}

#[test]
fn an_illegal_single_target_stops_before_copying_even_the_existing_card() {
    let (mut s, _, target) = attack(false, MODEL);
    s.target_object(target)
        .cast("Test Echo Theft")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(copies(&s).is_empty());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn reject_different_markers_scopes_and_cleanup() {
    for bad in [
        SOURCE.replace("counters_GE1_INK", "counters_GE1_OIL"),
        SOURCE.replace("Card.Creature+YouOwn", "Card.Creature"),
        SOURCE.replace("Creature.Bear+YouCtrl", "Creature.Bear+OppCtrl"),
        SOURCE.replace("TokenAttacking$ True", "TokenAttacking$ False"),
        SOURCE.replace("ExileCombat", "Exile"),
        SOURCE.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_new_copy_sees_the_other_creature_entering_in_the_same_event() {
    let model=MODEL.replace("Mode$ Attacks | ValidCard$ Card.Self","Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield");
    let (mut s, _, target) = attack(false, &model);
    s.target_object(target).pass_all();
    defend(&mut s, B);
    defend(&mut s, C);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
