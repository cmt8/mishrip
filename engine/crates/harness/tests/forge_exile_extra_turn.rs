//! D-2615. Grant now, check extra-turn replacements at the turn boundary.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Sundial of Echoes";
const DIAL:&str="Name:Test Sundial of Echoes
ManaCost:0
Types:Legendary Artifact
R:Event$ BeginTurn | ActiveZones$ Battlefield | ExtraTurn$ True | Skip$ True
R:Event$ Moved | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Away
SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Battlefield | Destination$ Exile | SubAbility$ Next
SVar:Next:DB$ AddTurn | Defined$ ReplacedCardLKIController | NumTurns$ 1
Oracle:Text.";
const BREAK: &str = "Name:Test Sundial Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const STEAL: &str = "Name:Test Sundial Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";
const SWEEP: &str = "Name:Test Sundial Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Artifact\nOracle:Text.";
const FIELD: &str = "Name:Test Sundial Haze\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const MILL: &str = "Name:Test Sundial Dust\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player\nOracle:Text.";
const COPY: &str = "Name:Test Sundial Replica\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Artifact\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DIAL, BREAK, STEAL, SWEEP, FIELD, MILL, COPY], &[]),
        2615,
    );
    sc.turn(A, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Sundial Crack",
            "Test Sundial Theft",
            "Test Sundial Storm",
            "Test Sundial Dust",
            "Test Sundial Replica",
        ],
    );
    sc
}

#[test]
fn last_controller_gets_the_turn_but_owner_gets_the_exile_card() {
    let mut sc = scene();
    let id = sc.card(C, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("exile") && text.contains("battlefield") && text.contains("extra turn"),
        "{text}"
    );
    s.cast("Test Sundial Theft").target_object(id).pass_all();
    s.cast("Test Sundial Crack").target_object(id).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(C, Exile, NAME).is_some());
    assert!(s.find(C, Graveyard, NAME).is_none());
    assert_eq!(s.st.turn.extra_turns.len(), 1);
    assert_eq!(s.st.turn.extra_turns[0].player, A);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.active, A);
        assert_eq!(g.st.turn.resume_after, Some(A));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn each_departing_permanent_gives_one_turn_in_apnap_order() {
    let mut sc = scene();
    for p in [B, C, A] {
        sc.card(p, Battlefield, NAME);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Sundial Storm").pass_all();
    assert_eq!(
        s.st.turn
            .extra_turns
            .iter()
            .map(|x| x.player)
            .collect::<Vec<_>>(),
        [A, B, C]
    );
    for p in [A, B, C] {
        assert!(s.find(p, Exile, NAME).is_some());
    }
    s.pass_all();
    assert_eq!(s.st.turn.active, C);
    assert_eq!(s.st.turn.resume_after, Some(A));
}
#[test]
fn legend_rule_on_a_token_copy_adds_a_turn_and_the_survivor_can_skip_it() {
    for remove in [true, false] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Sundial Replica").target_object(id).pass_all();
        assert_eq!(s.kind(), ChoiceKind::LegendRule);
        s.pick("keep original", |_, o| *o == OptionDesc::Card { card: id });
        assert_eq!(s.st.turn.extra_turns.len(), 1);
        assert_eq!(s.st.turn.extra_turns[0].player, A);
        if remove {
            s.cast("Test Sundial Crack").target_object(id).pass_all();
            assert_eq!(s.st.turn.extra_turns.len(), 2);
        }
        s.pass_all();
        assert_eq!(s.st.turn.active, if remove { A } else { B });
        assert_eq!(s.st.turn.extra_turns.len(), usize::from(remove));
    }
}
#[test]
fn only_the_replacement_that_applies_can_grant_the_turn() {
    for first in [true, false] {
        let mut sc = scene();
        let id = sc.card(C, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Sundial Haze");
        let mut s = Script::new(sc.build());
        s.cast("Test Sundial Crack").target_object(id).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, C));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "replacement",
                |_, o| matches!(o,OptionDesc::Replacement{source,..} if (*source==id)==first),
            );
            assert!(g.find(C, Exile, NAME).is_some());
            assert_eq!(g.st.turn.extra_turns.len(), usize::from(first));
            assert_eq!(
                g.count(|e| matches!(e, Event::ExtraTurnsGranted { player: C, .. })),
                usize::from(first)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn moving_from_the_library_does_not_apply() {
    let mut sc = scene();
    sc.card(C, Library, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Sundial Dust").target_player(C).pass_all();
    assert!(s.find(C, Graveyard, NAME).is_some());
    assert!(s.st.turn.extra_turns.is_empty());
}
#[test]
fn other_turn_recipients_counts_and_origins_remain_blocked() {
    assert!(forge_test_blockers(DIAL).is_empty());
    for bad in [
        DIAL.replace("ReplacedCardLKIController", "You"),
        DIAL.replace("NumTurns$ 1", "NumTurns$ 2"),
        DIAL.replace("Card.Self", "Card"),
        DIAL.replace("Origin$ Battlefield", "Origin$ All"),
        DIAL.replace("Destination$ Exile", "Destination$ Hand"),
        DIAL.replace("NumTurns$ 1", "NumTurns$ 1 | SubAbility$ Next"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
