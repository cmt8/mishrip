//! D-2334. See docs/rules-notes/d2334-paid-modes.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Crest";
const CREST: &str = r"Name:Trial Crest
ManaCost:0
Types:Creature Elk
PT:1/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fee | TriggerDescription$ Text.
SVar:Fee:AB$ ImmediateTrigger | Cost$ Mana<G\Times> | Announce$ Times | AnnounceMax$ 3 | ConditionCheckSVar$ Times | RememberSVarAmount$ Times | Execute$ Options | TriggerDescription$ Text.
SVar:Options:DB$ Charm | Choices$ Break,Clear,Heal | MinCharmNum$ 0 | CharmNum$ Count$TriggerRememberAmount
SVar:Break:DB$ Destroy | ValidTgts$ Artifact,Enchantment
SVar:Clear:DB$ ChangeZoneAll | ValidTgts$ Player | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card
SVar:Heal:DB$ GainLife | LifeAmount$ 3
Oracle:Text.";
const CHIP: &str = "Name:Trial Chip\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const BREAK: &str = "Name:Trial Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn enter(n: u32, target: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CREST, CHIP, BREAK], &[]),
        2334,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Island");
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    if target {
        sc.card(B, Battlefield, "Trial Chip");
    }
    sc.card(B, Hand, "Trial Break");
    sc.card(B, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    assert_eq!(s.count(|e| matches!(e, Event::ModesChosen { .. })), 0);
    s
}

fn offer(s: &mut Script, max: u32) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    assert!(player_view(&s.st, B).decision.is_none());
}

#[test]
fn three_payments_make_one_trigger_with_printed_order_and_later_targets() {
    let mut s = enter(4, true);
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("you may pay {G} up to three times")
            && text.contains("choose up to that many"),
        "{text}"
    );
    offer(&mut s, 3);
    s.respond(Response::Number(3)).pay();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![2, 1, 0]))
            .target("Trial Chip")
            .target_player(B);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(B, Exile, "Trial Chip").is_some());
        assert!(g.find(B, Exile, "Mountain").is_some());
        assert_eq!(g.st.player(A).life, 23);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn payment_survives_source_departure_and_caps_distinct_legal_modes() {
    let mut s = enter(2, false);
    s.pass().cast("Trial Break").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    offer(&mut s, 2);
    s.respond(Response::Number(1)).pay();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(
        s.options(),
        &[OptionDesc::Mode { index: 1 }, OptionDesc::Mode { index: 2 }]
    );
    s.respond(Response::Pick(vec![1])).pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn no_payment_and_zero_chosen_modes_are_different() {
    let mut none = enter(0, false);
    none.pass_all();
    assert!(none.st.stack.is_empty());
    for n in [0, 2] {
        let mut s = enter(2, true);
        offer(&mut s, 2);
        s.respond(Response::Number(n)).pay();
        if n > 0 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::ModesChosen { .. })),
            usize::from(n > 0)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
            usize::from(n > 0)
        );
    }
}

#[test]
fn respond_to_second_trigger_and_invalidate_its_sole_target() {
    let mut s = enter(3, true);
    offer(&mut s, 3);
    s.respond(Response::Number(3))
        .pay()
        .respond(Response::Pick(vec![0, 2]))
        .target("Trial Chip");
    s.pass()
        .cast("Trial Break")
        .target("Trial Chip")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn reject_mismatched_count_cost_and_mode_rules() {
    for bad in [
        CREST.replace("G\\Times", "G\\Other"),
        CREST.replace("G\\Times", "G G\\Times"),
        CREST.replace("Max$ 3", "Max$ 4"),
        CREST.replace("Max$ 3", "Max$ 0"),
        CREST.replace("CheckSVar$ Times", "CheckSVar$ Other"),
        CREST.replace("Amount$ Times", "Amount$ Other"),
        CREST.replace("MinCharmNum$ 0", "MinCharmNum$ 1"),
        CREST.replace("Count$TriggerRememberAmount", "Count$xPaid"),
        CREST.replace("Break,Clear,Heal", "Heal,Clear,Heal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
