//! D-2310. CR 603.12, 608.2b,h. See docs/rules-notes/d2310-discard-defender.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOST: &str = "Test Ash Singer";
const SINGER:&str="Name:Test Ash Singer
ManaCost:3
Types:Artifact Creature Golem
PT:3/3
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Pay | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Pay:DB$ Discard | Defined$ You | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ After
SVar:After:DB$ ImmediateTrigger | Execute$ Fade | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | TriggerDescription$ Text.
SVar:Fade:DB$ Pump | ValidTgts$ Creature.DefenderCtrl | NumAtt$ -X | NumDef$ -X | IsCurse$ True | SubAbility$ Close
SVar:X:Count$Valid Artifact.YouCtrl/Plus.Y
SVar:Y:Count$ValidGraveyard Artifact.YouOwn
SVar:Close:DB$ Cleanup | ClearRemembered$ True
Oracle:Test. You may discard a card. When you do, target creature defending player controls gets smaller.";
const GEAR: &str = "Test Ash Gear";
const ROCK: &str = "Name:Test Ash Gear\nManaCost:1\nTypes:Artifact\nOracle:";
const ELK: &str = "Test Ash Elk";
const BEAST: &str = "Name:Test Ash Elk\nManaCost:1\nTypes:Creature Elk\nPT:4/5\nOracle:";
const FORCE: &str = "Name:Test Ash Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Ash Fire\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Ash Guest\nManaCost:0\nTypes:Legendary Planeswalker Ember\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SINGER, ROCK, BEAST, FORCE, OUT, WALKER], &[]),
        2310,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 5);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, HOST);
    sc
}
fn attack(sc: Scenario, walker: bool) -> Script {
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, HOST).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("When you do") && text.contains("defending player controls"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        if walker {
            matches!(o, OptionDesc::AttackPlaneswalker { .. })
        } else {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s
}
fn discard(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("discard", |_, o| *o == OptionDesc::Accept);
    if s.kind() == ChoiceKind::Discard {
        s.pick(
            "gear",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==GEAR),
        );
    }
}
#[test]
fn target_after_discard_and_measure_both_counts_at_resolution() {
    for (walker, respond) in [(false, false), (true, true)] {
        let mut sc = scene();
        let elk = sc.card(B, Battlefield, ELK);
        let other = sc.card(C, Battlefield, ELK);
        let guest = sc.card(B, Battlefield, "Test Ash Guest");
        sc.counters(guest, CounterKind::LOYALTY, 4);
        sc.cards(A, Hand, &[GEAR, "Test Ash Fire"]);
        let mut s = attack(sc, walker);
        discard(&mut s);
        assert!(s.find(A, Graveyard, GEAR).is_some());
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(other)
            }));
        s.target_object(elk);
        assert_eq!(chars(&s.st, elk).power, Some(4));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if respond {
                g.cast("Test Ash Fire").target(GEAR).pass_all();
            }
            g.pass_all();
            assert_eq!(chars(&g.st, elk).power, Some(if respond { 3 } else { 2 }));
            assert_eq!(chars(&g.st, other).toughness, Some(5));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn decline_and_lack_of_a_target_are_independent() {
    for pay in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, GEAR);
        let mut s = attack(sc, false);
        if pay {
            discard(&mut s);
        } else {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.find(A, Graveyard, GEAR).is_some(), pay);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn defender_control_is_rechecked_before_the_penalty() {
    let mut sc = scene();
    let elk = sc.card(B, Battlefield, ELK);
    sc.cards(A, Hand, &[GEAR, "Test Ash Claim"]);
    let mut s = attack(sc, false);
    discard(&mut s);
    s.target_object(elk)
        .cast("Test Ash Claim")
        .target_object(elk)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, elk).power, Some(4));
}
#[test]
fn reject_an_unrelated_defender_or_discard_test() {
    for bad in [
        SINGER.replace("Card.Self", "Creature.YouCtrl"),
        SINGER.replace("GE1", "GE2"),
        SINGER.replace("When you do", "If you do"),
        SINGER.replace("ConditionPresent$ Card", "ConditionPresent$ Artifact"),
        SINGER.replace("Creature.DefenderCtrl", "Creature.OppCtrl"),
        SINGER.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
