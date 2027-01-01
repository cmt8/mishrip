//! D-775. See docs/rules-notes/d775-loan-equipment.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LANCE: &str = "Name:Test Moon Lance\nManaCost:3\nTypes:Artifact Equipment\nK:Equip:2\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Haste | AddPower$ 2 | AddToughness$ 2 | Description$ Text.\n\
S:Mode$ CantSacrifice | ValidCard$ Creature.EquippedBy\n\
S:Mode$ CantAttack | ValidCard$ Creature.EquippedBy | Target$ You,Planeswalker.YouCtrl\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Lend | TriggerDescription$ Text.\n\
SVar:Lend:DB$ GainControl | Defined$ Equipped | NewController$ TriggeredPlayer | LoseControl$ EOT | RememberControlled$ True | SubAbility$ Wake\n\
SVar:Wake:DB$ Untap | Defined$ Equipped | ConditionDefined$ Remembered | ConditionPresent$ Creature | ConditionCompare$ GE1 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const LYNX: &str = "Name:Test Moon Lynx\nManaCost:2\nTypes:Creature Cat\nPT:2/2\nOracle:";
const WALKER: &str = "Name:Test Moon Sage\nManaCost:1 W W\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Moon Fire\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn start() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LANCE, LYNX, WALKER, OUT], &[]),
        775,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    let lynx = sc.card(A, Battlefield, "Test Moon Lynx");
    sc.tapped(lynx);
    let lance = sc.card(A, Battlefield, "Test Moon Lance");
    sc.attach(lance, lynx);
    sc.card(B, Hand, "Test Moon Fire");
    let walker = sc.card(A, Battlefield, "Test Moon Sage");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lance)).join(" ");
    assert!(
        text.contains("gain control of equipped creature until end of turn")
            && text.contains("untap it"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.stack[0].controller, A);
    (s, lynx, lance)
}
#[test]
fn only_the_creature_is_lent_and_restrictions_follow_the_equipment() {
    let (mut s, id, lance) = start();
    s.pass_all();
    assert_eq!(s.who(), A);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pick("lend", |_, o| *o == OptionDesc::Accept);
        assert_eq!(chars(&g.st, id).controller, B);
        assert_eq!(chars(&g.st, lance).controller, A);
        assert_eq!(chars(&g.st, id).power, Some(4));
        assert!(!g.st.object(id).tapped && chars(&g.st, id).has(Keyword::Haste));
        for _ in 0..12 {
            if g.kind() != ChoiceKind::Priority {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        assert!(!g.has(|_, o| matches!(
            o,
            OptionDesc::Attack { defender: A, .. } | OptionDesc::AttackPlaneswalker { .. }
        )));
        assert!(g.has(|_, o| matches!(o, OptionDesc::Attack { defender: C, .. })));
        g.respond(Response::Pick(vec![]));
        g.cast("Test Moon Fire").target_object(lance).pass_all();
        assert_eq!(chars(&g.st, id).controller, B);
        assert_eq!(chars(&g.st, id).power, Some(2));
        assert!(!chars(&g.st, id).has(Keyword::Haste));
        for _ in 0..32 {
            if g.st.turn.active == C {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, C);
        assert_eq!(chars(&g.st, id).controller, A);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn declining_keeps_control_and_leaves_it_tapped() {
    let (mut s, id, _) = start();
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(s.st.object(id).tapped);
}
#[test]
fn use_the_last_known_attachment_after_the_equipment_leaves() {
    let (mut s, id, lance) = start();
    s.cast("Test Moon Fire")
        .target_object(lance)
        .pass_all()
        .pass_all()
        .pick("lend", |_, o| *o == OptionDesc::Accept);
    assert_eq!(chars(&s.st, id).controller, B);
    assert!(!s.st.object(id).tapped);
    assert!(!chars(&s.st, id).has(Keyword::Haste));
}
#[test]
fn reject_other_durations_untap_conditions_and_additional_memory_consumers() {
    for text in [
        LANCE.replace("LoseControl$ EOT", "LoseControl$ UntilEndOfCombat"),
        LANCE.replace("ConditionCompare$ GE1", "ConditionCompare$ EQ1"),
        LANCE.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | SubAbility$ Wake",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
