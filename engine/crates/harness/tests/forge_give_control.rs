//! D-1663. Prevention with immediate, nontargeted control transfer.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    testing::Scenario, turn::Step, view::player_view, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Passing Crest";
const CREST: &str = "Name:Test Passing Crest\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Bonus | TriggerDescription$ Text.\n\
 T:Mode$ ChangesController | ValidCard$ Card.Self | TriggerController$ TriggeredOriginalController | Execute$ Bonus | Secondary$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Bonus:DB$ Draw | NumCards$ 1\n\
 R:Event$ DamageDone | ValidTarget$ Card.Self | ActiveZones$ Battlefield | PreventionEffect$ True | AlwaysReplace$ True | ReplaceWith$ Choose | Description$ Text.\n\
 SVar:Choose:DB$ ChoosePlayer | Choices$ Opponent | ChoiceTitle$ Choose a recipient | SubAbility$ Give\n\
 SVar:Give:DB$ GainControl | NewController$ ChosenPlayer | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearChosenPlayer$ True\nOracle:Text.";
const DOUBLE: &str = "Name:Test Double Hail\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
 SVar:More:DB$ DealDamage | Defined$ Targeted | NumDmg$ 1\nOracle:Text.";
const STORM: &str = "Name:Test Shared Hail\nManaCost:0\nTypes:Instant\n\
 A:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Hard Rain\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";

fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[CREST, DOUBLE, STORM, LAW], &[]),
        1663,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Shared Hail", "Test Double Hail"]);
    sc
}
fn prompt(s: &Script, object: ObjectId, p: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::GiveControl { object });
    assert_eq!(s.decision().player, p);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Player { player: p }));
    assert!(decision_prompt(&player_view(&s.st, p), s.decision()).contains(NAME));
}
fn choose(s: &mut Script, p: PlayerId) {
    s.pick("recipient", |_, o| *o == OptionDesc::Player { player: p });
}
fn triggers(s: &Script) -> Vec<PlayerId> {
    s.st.stack.iter().map(|o| o.controller).collect()
}
#[test]
fn two_hits_in_one_resolution_change_control_before_each_next_instruction() {
    let mut sc = scene(3);
    let id = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("an opponent of your choice gains control")
            && words.contains("lose control"),
        "{words}"
    );
    s.cast("Test Double Hail").target_object(id).pass_all();
    prompt(&s, id, B);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    choose(&mut s, A);
    prompt(&s, id, A);
    assert_eq!(controller_of(&s.st, id), A);
    assert_eq!(s.st.pending_triggers.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, C);
        assert_eq!(controller_of(&g.st, id), C);
        assert_eq!(g.st.object(id).damage_marked, 0);
        assert_eq!(triggers(g), [A, B]);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, B).len(), 1);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, A).len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn simultaneous_damage_uses_public_apnap_choices_and_one_batch_of_transfers() {
    let mut sc = scene(3);
    let second = sc.card(C, Battlefield, NAME);
    let first = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Shared Hail").pass_all();
    prompt(&s, first, A);
    choose(&mut s, C);
    prompt(&s, second, C);
    assert_eq!(controller_of(&s.st, first), A);
    assert!(s.st.pending_triggers.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for p in [A, B, C] {
            let v = player_view(&g.st, p);
            assert_eq!(v.public_transfers, [(first, C)]);
            assert_eq!(v.decision.is_some(), p == C);
        }
        choose(g, B);
        assert_eq!(controller_of(&g.st, first), C);
        assert_eq!(controller_of(&g.st, second), B);
        assert_eq!(triggers(g), [A, C]);
        assert!(player_view(&g.st, C).public_transfers.is_empty());
        g.pass_all().pass_all();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn unpreventable_damage_still_transfers_before_the_lethal_damage_check() {
    for unpreventable in [false, true] {
        let mut sc = scene(2);
        let id = sc.card(A, Battlefield, NAME);
        if unpreventable {
            sc.card(A, Battlefield, "Test Hard Rain");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Shared Hail").pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::ControlChanged{object,controller:B}if *object==id)),
            1
        );
        if unpreventable {
            assert_eq!(triggers(&s), [A, B]);
            assert!(s.find(A, Graveyard, NAME).is_some());
        } else {
            assert_eq!(triggers(&s), [A]);
            assert_eq!(controller_of(&s.st, id), B);
            assert_eq!(s.st.object(id).damage_marked, 0);
        }
    }
}

#[test]
fn reject_conflicting_prevention_modes_and_other_control_instructions() {
    for bad in [
        CREST.replace("AlwaysReplace$ True", "AlwaysReplace$ False"),
        CREST.replace(
            "AlwaysReplace$ True",
            "AlwaysReplace$ True | ExecuteMode$ PerSource",
        ),
        CREST.replace("Choices$ Opponent", "Choices$ Player"),
        CREST.replace("ValidTarget$ Card.Self", "ValidTarget$ Creature"),
        CREST.replace("NewController$ ChosenPlayer", "NewController$ You"),
        CREST.replace("SubAbility$ End", "SubAbility$ End | LoseControl$ EOT"),
        CREST.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
