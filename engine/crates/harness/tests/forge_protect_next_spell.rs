//! D-339. The next matching spell can't be countered. Synthetic inputs.
use card_model::{CardType, describe::rules_text};
use engine_core::{GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test Unbroken Passage\nManaCost:no cost\nTypes:Land\n\
A:AB$ DelayedTrigger | Cost$ T | Mode$ SpellCast | ThisTurn$ True | Static$ True | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Ward | SpellDescription$ Text.\n\
SVar:Ward:DB$ Effect | RememberObjects$ TriggeredCard | ForgetOnMoved$ Stack | ReplacementEffects$ Barrier\n\
SVar:Barrier:Event$ Counter | ValidSA$ Spell | ValidCard$ Card.IsRemembered | Layer$ CantHappen | Description$ Text.\n\
Oracle:{T}: The next spell you cast this turn can't be countered.";
const PLAN: &str = "Name:Test Silent Scheme\nManaCost:0\nTypes:Instant\n\
A:SP$ DelayedTrigger | Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | ThisTurn$ True | Static$ True | Execute$ Stay | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Stay:DB$ Effect | RememberObjects$ TriggeredCard | ForgetOnMoved$ Stack | ReplacementEffects$ Guard\n\
SVar:Guard:Event$ Counter | ValidSA$ Spell | ValidCard$ Card.IsRemembered | Layer$ CantHappen\n\
SVar:Take:DB$ Draw\n\
Oracle:The next instant or sorcery spell you cast this turn can't be countered. Draw a card.";
const GAIN: &str = "Name:Test Quiet Stream\nManaCost:0\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
const PEBBLE: &str = "Name:Test Passage Pebble\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const STOP: &str = "Name:Test Refute Stream\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Heal | SpellDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Counter target spell. You gain 3 life.";
const COPY: &str = "Name:Test Relay Stream\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GATE, PLAN, GAIN, PEBBLE, STOP, COPY], &[]),
        339,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}

#[test]
fn a_matching_cast_is_protected_before_priority_and_still_a_legal_target() {
    let mut sc = setup();
    let plan = sc.card(A, Zone::Hand, "Test Silent Scheme");
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Passage Pebble",
            "Test Quiet Stream",
            "Test Quiet Stream",
        ],
    );
    sc.cards(
        B,
        Zone::Hand,
        &[
            "Test Quiet Stream",
            "Test Refute Stream",
            "Test Refute Stream",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = &rules_text(s.st.card_def(plan))[0];
    assert!(
        text.contains("The next instant or sorcery spell you cast this turn can't be countered"),
        "{text}"
    );
    s.cast("Test Silent Scheme").pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert!(s.st.delayed.is_empty());
    s.pass().cast("Test Quiet Stream");
    assert!(!s.st.stack[0].uncounterable);
    s.pass_all().cast("Test Passage Pebble");
    assert!(!s.st.stack[0].uncounterable);
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(
        player_view(&s.st, B).players[0].protect_next_spell,
        [vec![CardType::Instant, CardType::Sorcery]]
    );
    s.cast("Test Quiet Stream");
    let spell = s.st.stack[0].id;
    assert_eq!(s.st.stack.len(), 1);
    assert!(player_view(&s.st, B).stack[0].uncounterable);
    assert!(s.st.player(A).protect_next_spell.is_empty());
    s.pass()
        .cast("Test Refute Stream")
        .target_object(spell)
        .pass_all();
    assert_eq!(s.st.player(B).life, 25);
    assert!(s.st.stack_object(spell).is_some());
    s.pass_all().cast("Test Quiet Stream");
    assert_eq!(s.st.player(A).life, 22);
    let next = s.st.stack[0].id;
    s.pass()
        .cast("Test Refute Stream")
        .target_object(next)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 22);
}

#[test]
fn overlapping_instructions_apply_to_the_same_spell_and_do_not_copy() {
    let mut sc = setup();
    sc.card(A, Zone::Battlefield, "Test Unbroken Passage");
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Silent Scheme",
            "Test Quiet Stream",
            "Test Relay Stream",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Silent Scheme")
        .pass_all()
        .activate("Test Unbroken Passage")
        .pass_all();
    assert_eq!(s.st.player(A).protect_next_spell.len(), 2);
    s.cast("Test Quiet Stream");
    let spell = s.st.stack[0].id;
    assert!(s.st.player(A).protect_next_spell.is_empty());
    s.cast("Test Relay Stream").target_object(spell).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack[0].uncounterable);
    assert!(!s.st.stack[1].uncounterable);
}

#[test]
fn the_unrestricted_version_also_covers_artifacts() {
    let mut sc = setup();
    let gate = sc.card(A, Zone::Battlefield, "Test Unbroken Passage");
    sc.card(A, Zone::Hand, "Test Passage Pebble");
    let mut s = Script::new(sc.build());
    let text = &rules_text(s.st.card_def(gate))[0];
    assert!(
        text.contains("The next spell you cast this turn can't be countered"),
        "{text}"
    );
    s.activate("Test Unbroken Passage")
        .pass_all()
        .cast("Test Passage Pebble");
    assert!(s.st.stack[0].uncounterable);
}

#[test]
fn cleanup_expires_unspent_protection() {
    let mut sc = setup();
    sc.turn(A, Step::End);
    sc.card(A, Zone::Battlefield, "Test Unbroken Passage");
    sc.card(A, Zone::Hand, "Test Quiet Stream");
    let mut s = Script::new(sc.build());
    s.activate("Test Unbroken Passage").pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.player(A).protect_next_spell.is_empty());
    s.pass().cast("Test Quiet Stream");
    assert!(!s.st.stack[0].uncounterable);
}

#[test]
fn require_the_immediate_listener_and_its_exact_prohibition() {
    for bad in [
        GATE.replace("Static$ True | ", ""),
        GATE.replace("ThisTurn$ True", "ThisTurn$ False"),
        GATE.replace("SpellCast", "SpellCastOrCopy"),
        GATE.replace("ActivatingPlayer$ You", "ActivatingPlayer$ Opponent"),
        GATE.replace("TriggeredCard", "Self"),
        GATE.replace("Moved$ Stack", "Moved$ Hand"),
        GATE.replace("ValidSA$ Spell", "ValidSA$ Ability"),
        GATE.replace("Card.IsRemembered", "Card.Self"),
        GATE.replace("Layer$ CantHappen", "Layer$ Other"),
        GATE.replace("Layer$ CantHappen", "Layer$ CantHappen | Optional$ True"),
        GATE.replace(
            "ReplacementEffects$ Barrier",
            "ReplacementEffects$ Barrier | Duration$ Permanent",
        ),
        GATE.replace("The next", "Each"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const GUARD: &str = "Name:Test Quiet Guard\nManaCost:RG RG\nTypes:Creature Goblin\nPT:2/2\n\
 R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\n\
 A:AB$ Effect | Cost$ RG | ReplacementEffects$ Hold | RememberObjects$ TargetedSource | ForgetOnMoved$ Stack | ValidTgts$ Card | TgtZone$ Stack | TargetType$ Spell | SpellDescription$ Text.\n\
 SVar:Hold:Event$ Counter | ValidCard$ Card.IsRemembered | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:This spell can't be countered. Target spell can't be countered.";

fn guard_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GUARD, GAIN, STOP, COPY], &[]),
        1503,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn cr_701_6_an_activated_shield_starts_on_resolution_and_does_not_copy() {
    for response in [false, true] {
        let mut sc = guard_scene();
        let guard = sc.card(A, Zone::Battlefield, "Test Quiet Guard");
        sc.card(A, Zone::Battlefield, "Mountain");
        sc.cards(
            A,
            Zone::Hand,
            &[
                "Test Quiet Stream",
                "Test Relay Stream",
                "Test Quiet Stream",
            ],
        );
        sc.card(B, Zone::Hand, "Test Refute Stream");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guard)).join(" ").to_lowercase();
        assert!(text.contains("target spell can't be countered"), "{text}");
        s.cast("Test Quiet Stream");
        let spell = s.st.stack[0].id;
        s.activate("Test Quiet Guard").target_object(spell).pay();
        assert!(!s.st.stack[0].uncounterable);
        if !response {
            s.pass_all();
            assert!(player_view(&s.st, B).stack[0].uncounterable);
            s.cast("Test Relay Stream").target_object(spell).pass_all();
            assert!(!s.st.stack[1].uncounterable);
            s.pass_all();
        }
        s.pass().cast("Test Refute Stream").target_object(spell);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            assert_eq!(game.st.player(B).life, 23);
            assert_eq!(game.st.stack_object(spell).is_none(), response);
            game.pass_all();
            assert!(game.st.stack.is_empty());
            assert_eq!(game.st.player(A).life, if response { 20 } else { 24 });
            game.cast("Test Quiet Stream");
            assert!(!game.st.stack[0].uncounterable);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_activated_shield_can_protect_an_opponents_spell() {
    let mut sc = guard_scene();
    sc.card(A, Zone::Battlefield, "Test Quiet Guard");
    sc.card(A, Zone::Battlefield, "Forest");
    sc.card(B, Zone::Hand, "Test Quiet Stream");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Quiet Stream").pass();
    let target = s.st.stack[0].id;
    s.activate("Test Quiet Guard")
        .target_object(target)
        .pay()
        .pass_all();
    assert!(s.st.stack[0].uncounterable);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 22);
}

#[test]
fn stack_protection_requires_a_single_spell_with_the_correct_link() {
    for bad in [
        GUARD.replace("ValidTgts$ Card", "ValidTgts$ Creature"),
        GUARD.replace("ForgetOnMoved$ Stack", "ForgetOnMoved$ Battlefield"),
        GUARD.replace("TargetType$ Spell", "TargetType$ Activated"),
        GUARD.replace("Card.IsRemembered", "Card.Self"),
        GUARD.replace("Card.IsRemembered", "Card.IsRemembered | CheckSVar$ Limit"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
