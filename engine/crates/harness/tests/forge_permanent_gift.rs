//! D-1669. A permanent gives its gift through an ordinary entry trigger.
use card_model::{Gift, OptionalCostKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tide Artisan";
const TOKEN: &str = "Test Sea Giant";
const GIANT: (&str, &str) = (
    "u_8_8_octopus",
    "Name:Test Sea Giant\nManaCost:no cost\nColors:blue\nTypes:Creature Octopus\nPT:8/8\nOracle:",
);
const ARTISAN:&str="Name:Test Tide Artisan\nManaCost:0\nTypes:Creature Wizard\nPT:2/2
K:Gift
SVar:GiftAbility:DB$ Token | TokenOwner$ Promised | TokenScript$ u_8_8_octopus | LockTokenScript$ True | GiftDescription$ an Octopus
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | Execute$ Trace | TriggerDescription$ Text.
SVar:Trace:DB$ CopyPermanent | ValidTgts$ Permanent.Creature+token+ThisTurnEntered\nOracle:Text.";
const ARCHER:&str="Name:Test Tide Archer\nManaCost:0\nTypes:Creature Archer\nPT:2/2
K:Gift
SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card
T:Mode$ ChangesZone | ValidCard$ Card.Self+PromisedGift | Origin$ Any | Destination$ Battlefield | Execute$ More | TriggerDescription$ Text.
SVar:More:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const SHIELD: &str = "Name:Test Cover\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HUSH: &str = "Name:Test Silence Hall\nManaCost:1\nTypes:Artifact\nS:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror Tide\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const COPY: &str = "Name:Test Mirror Stamp\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Short Rain\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[ARTISAN, ARCHER, SHIELD, REMOVE, HUSH, MIRROR, COPY, COUNTER],
            &[GIANT],
        ),
        1669,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(C, Battlefield, "Test Cover");
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Tide Archer",
            "Test Cut",
            "Test Mirror Tide",
            "Test Mirror Stamp",
            "Test Short Rain",
        ],
    );
    sc
}
fn promise(s: &mut Script, name: &str, yes: bool) {
    s.cast(name);
    assert_eq!(
        s.kind(),
        ChoiceKind::Gift(if name == NAME {
            Gift::Octopus
        } else {
            Gift::Card
        })
    );
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C },
            OptionDesc::Decline
        ]
    );
    s.pick("gift", |_, o| {
        *o == if yes {
            OptionDesc::Player { player: C }
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
}
fn count(s: &Script, owner: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).is_token
                && chars(&s.st, id).name == TOKEN
                && chars(&s.st, id).controller == owner
        })
        .count()
}
#[test]
fn gift_is_nontargeted_and_waits_on_the_stack_even_if_its_source_leaves() {
    let mut s = Script::new(game().build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    for term in [
        "Gift an Octopus",
        "when this creature enters",
        "8/8 blue Octopus",
    ] {
        assert!(text.contains(term), "{text}");
    }
    promise(&mut s, NAME, true);
    assert_eq!(
        player_view(&s.st, B).stack[0].optional,
        Some(OptionalCostKind::Gift(C.0))
    );
    assert_eq!(count(&s, C), 0);
    s.pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(count(&s, C), 0);
    s.cast("Test Cut").target_object(source).pay().pass_all();
    assert!(!s.st.still_there(source));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(count(g, C), 1);
        let token = g.find(C, Battlefield, TOKEN).unwrap();
        assert!(!g.st.object(token).tapped);
        assert_eq!(chars(&g.st, token).power, Some(8));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn the_gift_can_itself_be_copied_at_the_end_of_the_turn() {
    let mut s = Script::new(game().build());
    promise(&mut s, NAME, true);
    s.pass_all().pass_all();
    let token = s.find(C, Battlefield, TOKEN).unwrap();
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.target_object(token).pass_all();
    assert_eq!(count(&s, A), 1);
    assert_eq!(count(&s, C), 1);
}
#[test]
fn a_spell_copy_inherits_the_promise_but_a_permanent_copy_does_not() {
    let mut s = Script::new(game().build());
    promise(&mut s, NAME, true);
    s.cast("Test Mirror Tide").target(NAME).pay().pass_all();
    for _ in 0..2 {
        s.pass_all().pass_all();
    }
    assert_eq!(count(&s, C), 2);
    s.cast("Test Mirror Stamp").target(NAME).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(count(&s, C), 2);
}
#[test]
fn decline_countering_and_entry_suppression_each_prevent_delivery() {
    for (yes, counter, hush) in [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ] {
        let mut sc = game();
        if hush {
            sc.card(B, Battlefield, "Test Silence Hall");
        }
        let mut s = Script::new(sc.build());
        promise(&mut s, NAME, yes);
        if counter {
            s.cast("Test Short Rain").target(NAME).pay();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(count(&s, C), 0);
        assert_eq!(s.find(A, Battlefield, NAME).is_some(), !counter);
    }
}
#[test]
fn a_separate_entry_trigger_checks_the_same_promise() {
    for yes in [false, true] {
        let mut s = Script::new(game().build());
        let life = s.st.player(A).life;
        promise(&mut s, "Test Tide Archer", yes);
        s.pass_all();
        if yes {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all().pass_all();
        }
        assert_eq!(s.st.player(A).life, life + if yes { 4 } else { 0 });
        assert_eq!(s.st.zones.hands[C.index()].len(), usize::from(yes));
    }
}
#[test]
fn wrong_recipients_shapes_and_conflicting_payments_are_rejected() {
    for (from, to) in [
        ("Defined$ Promised", "Defined$ You"),
        ("a card", "a Food"),
        ("K:Gift", "K:Gift\nK:Gift"),
        ("K:Gift", "K:Gift\nK:Kicker:1"),
        ("K:Gift\n", ""),
        ("Draw |", "Draw | NumCards$ 2 |"),
    ] {
        assert!(
            !forge_test_blockers(&ARCHER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
