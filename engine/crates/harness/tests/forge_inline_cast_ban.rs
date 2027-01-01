//! D-2271. A restriction follows the caster even when plot waives the mana cost.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Tutor";
const TUTOR:&str="Name:Test Cloud Tutor
ManaCost:0
Types:Planeswalker Toy
Loyalty:4
S:Mode$ CantBeCast | ValidCard$ Card.Self | EffectZone$ All | Caster$ Player.Active | CheckSVar$ Count$YourTurns | SVarCompare$ LE2 | Description$ Text.
A:AB$ ChangeZone | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | Origin$ Hand | Destination$ Exile | ChangeType$ Card.nonLand+cmcLE2 | RememberChanged$ True | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ AlterAttribute | Defined$ Remembered | Attributes$ Plotted | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
A:AB$ Effect | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | Triggers$ Whenever | SpellDescription$ Text.
SVar:Whenever:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Echo | TriggerZones$ Command
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True
Oracle:For copies, you may choose new targets.";
const RELIC: &str = "Name:Test Cloud Gem\nManaCost:3\nTypes:Artifact\nOracle:";
const GIFT: &str = "Name:Test Cloud Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TUTOR, RELIC, GIFT], &[]),
        2271,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 12);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 4);
    (sc, id)
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("loyalty",|_,o| matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.index==index)).pass_all();
}
fn main_phase(s: &mut Script, count: u32) {
    for _ in 0..110 {
        if s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.st.player(A).turns_started == count
        {
            return;
        }
        s.pass();
    }
    panic!("missed turn {count}");
}

#[test]
fn cr_601_3_first_turn_limit_applies_to_hand_and_plotted_casts() {
    for plot in [false, true] {
        let (mut sc, id) = scene();
        let other = sc.card(A, Hand, NAME);
        sc.cards(A, Hand, &["Test Cloud Gem", "Forest"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("first or second turn"), "{text}");
        assert!(!s.can_cast(NAME));
        activate(&mut s, id, 2);
        assert_eq!(s.options(), [OptionDesc::Card { card: other }]);
        s.respond(Response::Pick(if plot { vec![0] } else { vec![] }));
        assert_eq!(
            s.count(|e| matches!(e, Event::Plotted { .. })),
            usize::from(plot)
        );
        assert!(s.find(A, if plot { Exile } else { Hand }, NAME).is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        main_phase(&mut s, 2);
        assert!(!s.can_cast(NAME) && !s.can_cast_with(NAME));
        main_phase(&mut s, 3);
        if plot {
            s.cast_with(NAME);
        } else {
            s.cast(NAME);
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 1);
    }
}

#[test]
fn cr_603_7_a_turn_long_copy_effect_survives_the_walker_and_allows_new_targets() {
    let (mut sc, id) = scene();
    sc.cards(A, Hand, &["Test Cloud Gift"; 3]);
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 3);
    assert!(s.find(A, Graveyard, NAME).is_some());
    for _ in 0..2 {
        s.cast("Test Cloud Gift").target_player(A).pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.target_player(B).pass_all().pass_all();
    }
    assert_eq!([s.st.player(A).life, s.st.player(B).life], [42, 42]);
    main_phase(&mut s, 2);
    s.cast("Test Cloud Gift").target_player(A).pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 2);
}

#[test]
fn reject_other_turn_counts_and_activation_contexts() {
    for (from, to) in [
        ("Count$YourTurns", "Count$Turns"),
        ("Count$YourTurns", "Count$YourTurns/Plus.1"),
        ("LE2", "GE2"),
        ("Player.Active", "Opponent"),
        ("EffectZone$ All", "EffectZone$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&TUTOR.replacen(from, to, 1)).is_empty(),
            "{to}"
        );
    }
}
