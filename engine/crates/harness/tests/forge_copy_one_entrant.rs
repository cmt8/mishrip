//! D-1109. A single choice from a particular graveyard entry event.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echoing Ridge";
const RIDGE:&str="Name:Test Echoing Ridge
ManaCost:no cost
Types:Land Creature Spirit
PT:1/5
T:Mode$ ChangesZoneAll | ValidCards$ Creature.Other+YouCtrl+wasCastFromGraveyard,Creature.Other+YouCtrl+ThisTurnEnteredFrom_Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Echo | TriggerDescription$ Text.
SVar:Echo:DB$ CopyPermanent | Choices$ Card.TriggeredCards | ChoiceTitle$ Choose an entrant
Oracle:Whenever one or more other creatures you control enter from a graveyard or after being cast from one, copy one. This ability triggers only once each turn.";
const CALL:&str="Name:Test Awakening Breeze
ManaCost:X
Types:Sorcery
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | SubAbility$ Raise | SpellDescription$ Text.
SVar:Raise:DB$ ChangeZone | Origin$ Hand,Graveyard | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ X | Tapped$ True
SVar:X:Count$xPaid
Oracle:Text.";
const OWL: &str = "Name:Test Owl Crag\nManaCost:no cost\nTypes:Land Creature Bird\nPT:3/3\nK:Shroud\nOracle:Shroud";
const CROW: &str =
    "Name:Test Crow Crag\nManaCost:no cost\nTypes:Land Creature Bird\nPT:1/3\nOracle:";
const HILL: &str =
    "Name:Test Wolf Hill\nManaCost:no cost\nTypes:Land Creature Wolf\nPT:2/1\nOracle:";
const KILL: &str = "Name:Test New Night\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ELK: &str = "Name:Test Ash Elk\nManaCost:0\nTypes:Creature Elk\nPT:1/1\n\
K:Escape:R ExileFromGrave<2/Card.Other/other>\n\
K:etbCounter:P1P1:2:ValidCard$ Card.Self+escaped:CARDNAME escapes with two +1/+1 counters on it.\nOracle:Text.";
const SPELL: &str = "Test Awakening Breeze";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RIDGE, CALL, OWL, CROW, HILL, KILL, ELK], &[]),
        1109,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Mountain"; 6]);
    sc.cards(A, Hand, &[SPELL, SPELL]);
    sc
}
fn tokens(s: &Script) -> Vec<String> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .map(|id| {
            assert!(!s.st.object(id).tapped);
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
            chars(&s.st, id).name
        })
        .collect()
}
fn raise(s: &mut Script, n: usize) {
    s.cast(SPELL).x(n as u32).target_player(B).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), n);
    s.respond(Response::Pick((0..n).collect()));
}
#[test]
fn mixed_group_offers_only_graveyard_entries_including_shroud_and_a_former_permanent() {
    for pick_former in [false, true] {
        let mut sc = scene();
        let watcher = sc.card(A, Battlefield, NAME);
        sc.cards(A, Graveyard, &["Test Crow Crag", "Test Owl Crag", "Island"]);
        sc.cards(A, Hand, &["Test Wolf Hill", "Test New Night"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(watcher)).join(" ");
        assert!(
            text.contains("one or more other creatures you control")
                && text.contains("entered or were cast from a graveyard")
                && text.contains("one of those creatures")
                && text.contains("only once each turn"),
            "{text}"
        );
        raise(&mut s, 4);
        assert_eq!(s.st.stack.len(), 1);
        let crow = s.find(A, Battlefield, "Test Crow Crag").unwrap();
        let owl = s.find(A, Battlefield, "Test Owl Crag").unwrap();
        s.cast("Test New Night")
            .target_object(crow)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCopyModel, A));
        assert_eq!(s.options().len(), 2);
        let (desired, name) = if pick_former {
            (crow, "Test Crow Crag")
        } else {
            (owl, "Test Owl Crag")
        };
        let index=s.options().iter().position(|o|matches!(o,OptionDesc::CopyCandidate{object,name:n} if *object==desired && n==name)).unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![index]));
            assert_eq!(tokens(g), [name]);
            raise(g, 1);
            assert!(g.st.stack.is_empty());
            assert_eq!(tokens(g), [name]);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn own_arrival_and_a_hand_entry_leave_the_limit_unused() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &[NAME, "Island", "Mountain", "Test Ash Elk"]);
    sc.card(A, Hand, "Test Owl Crag");
    let mut s = Script::new(sc.build());
    raise(&mut s, 4);
    assert!(s.st.stack.is_empty());
    assert!(tokens(&s).is_empty());
}
#[test]
fn casting_from_hand_does_not_use_the_limit_but_escape_counts_and_counters_do_not_copy() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Ash Elk");
    sc.cards(A, Graveyard, &["Test Ash Elk", "Island", "Mountain"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Elk").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast_with("Test Ash Elk").pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(tokens(&s), ["Test Ash Elk"]);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|id| s.st.object(*id).counters_of(CounterKind::PlusOne) == 2)
    );
}
#[test]
fn mismatched_group_and_unsupported_copy_modifications_stay_blocked() {
    for bad in [
        RIDGE.replace("Other+YouCtrl+wasCast", "Other+OppCtrl+wasCast"),
        RIDGE.replace("ThisTurnEnteredFrom_Graveyard", "ThisTurnEnteredFrom_Exile"),
        RIDGE.replace("ActivationLimit$ 1", "ActivationLimit$ 2"),
        RIDGE.replace(
            "Choices$ Card.TriggeredCards",
            "Choices$ Card.TriggeredCard",
        ),
        RIDGE.replace("ChoiceTitle$", "NumCopies$ 2 | ChoiceTitle$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
