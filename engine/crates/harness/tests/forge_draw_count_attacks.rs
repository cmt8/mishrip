//! D-680. Entry words, draws this way and attacks on one player.
//! See docs/rules-notes/d680-draw-count-and-attacks.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Weather Post";
const POST:&str="Name:Test Weather Post
ManaCost:0
Types:Enchantment
K:ETBReplacement:Other:Path
SVar:Path:DB$ GenericChoice | Choices$ Rain,Dust | Defined$ You | SetChosenMode$ True | ShowChoice$ ExceptSelf | SpellDescription$ Text.
SVar:Rain:DB$ Pump | SpellDescription$ Rain
SVar:Dust:DB$ Pump | SpellDescription$ Dust
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeRain | AddTrigger$ Share | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeDust | AddTrigger$ Guard | Description$ Text.
SVar:Share:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Deal | Secondary$ True | TriggerDescription$ Text.
SVar:Deal:DB$ Draw | Defined$ Opponent | NumCards$ 1 | RememberDrawn$ True | SubAbility$ Collect
SVar:Collect:DB$ Draw | Defined$ You | NumCards$ Remembered$Amount | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Guard:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ You | AttackingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Cloud | Secondary$ True | TriggerDescription$ Text.
SVar:Cloud:DB$ Radiation | Defined$ TriggeredAttackingPlayer | Num$ X
SVar:X:TriggerObjectsAttackers$Amount/Times.2
Oracle:Text.";
const EXTRA: &str = "Name:Test Weather Log\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";
const GUIDE: &str = "Name:Test Weather Guide\nManaCost:2\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
const CLOUD: &str = "Name:Test Small Cloud\nManaCost:1\nTypes:Creature Elemental\nPT:2/1\nOracle:";
const STOP: &str = "Name:Test Clear Skies\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[POST, EXTRA, GUIDE, CLOUD, STOP], &[]),
        680,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Hand, &[NAME, "Test Clear Skies"]);
    sc
}
fn choose(sc: Scenario, word: &str) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s.pick(
        "word",
        |_, o| matches!(o,OptionDesc::Word(w) if w.word().text()==word),
    );
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("each card drawn this way"), "{text}");
    assert!(
        text.contains(
            "with one or more creatures, that attacking player gets twice that many rad counters"
        ),
        "{text}"
    );
    s
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..200 {
        if (s.st.turn.active, s.st.turn.step) == (p, step) {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass();
    }
    panic!("step unreachable");
}
#[test]
fn count_cards_including_extra_draws_and_replaced_recipients() {
    for (effect, want) in [
        (None, vec![B, C, A, A]),
        (Some((B, "Test Weather Log")), vec![B, B, C, A, A, A]),
        (Some((A, "Test Weather Guide")), vec![A; 4]),
    ] {
        let mut sc = scene();
        if let Some((p, name)) = effect {
            sc.card(p, Battlefield, name);
        }
        let mut s = choose(sc, "Rain");
        advance(&mut s, A, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        let start = s.events.len();
        s.pass_all();
        let drawn: Vec<_> = s.events[start..]
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player, .. } => Some(*player),
                _ => None,
            })
            .collect();
        assert_eq!(drawn, want);
    }
}
#[test]
fn only_creatures_declared_against_this_player_count_even_after_a_departure() {
    let mut sc = scene();
    let group = sc.cards(B, Battlefield, &["Test Small Cloud"; 3]);
    let mut s = choose(sc, "Dust");
    advance(&mut s, B, Step::DeclareAttackers);
    for (&attacker, defender) in group.iter().zip([A, C, A]) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(B));
    assert_eq!(s.st.stack[0].facts.amount, 2);
    while s.who() != A {
        s.pass();
    }
    s.cast("Test Clear Skies")
        .target_object(group[0])
        .pay()
        .pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(g.st.player(B).counters_of(CounterKind::RAD), 4);
        for p in [A, C] {
            assert_eq!(g.st.player(p).counters_of(CounterKind::RAD), 0);
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn reject_mismatched_draw_and_attacker_conditions() {
    for bad in [
        POST.replace("RememberDrawn$ True", "RememberDrawn$ False"),
        POST.replace("NumCards$ Remembered$Amount", "NumCards$ 1"),
        POST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        POST.replace("AttackedTarget$ You", "AttackedTarget$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
