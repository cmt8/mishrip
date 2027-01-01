//! D-2356. CR 701.65b, 701.66b, 701.67c, 702.189b.
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response,
    mana::ManaType::{Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Four Reader\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\nT:Mode$ ElementalBend | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const WIND: &str = "Name:Test Valley Wind\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\nSVar:Lift:DB$ Airbend | ValidTgts$ Permanent.nonLand+Other+YouCtrl | TargetMin$ 0 | TargetMax$ Many\nSVar:Many:Count$Valid Permanent.nonLand+Other+YouCtrl\nOracle:Airbend any number of other target nonland permanents you control.";
const STONE: &str = "Name:Test Valley Path\nManaCost:0\nTypes:Instant\nA:SP$ Earthbend | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FLAME: &str = "Name:Test Valley Flame\nManaCost:0\nTypes:Creature Elemental\nPT:1/1\nK:Firebending:2\nOracle:Text.";
const TIDE: &str = "Name:Test Valley Tide\nManaCost:0\nTypes:Enchantment\nA:AB$ GainLife | Cost$ Waterbend<2> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FLOW: &str = "Name:Test Valley Flow\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 2 | SubAbility$ Drop | SpellDescription$ Text.\nSVar:Drop:DB$ Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose | UnlessCost$ Waterbend<2> | UnlessPayer$ You\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, WIND, STONE, FLAME, TIDE, FLOW], &[]),
        2356,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 20);
        let watcher = sc.card(p, Battlefield, "Test Four Reader");
        sc.tapped(watcher);
    }
    sc
}

#[test]
fn airbend_observes_the_group_only_once_after_all_departures() {
    for (pick, n) in [(vec![], 0), (vec![1, 2], 1), (vec![0, 1], 0)] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Valley Tide");
        sc.card(A, Battlefield, "Test Valley Tide");
        sc.card(A, Hand, "Test Valley Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Wind").pass_all();
        let count = pick.len();
        s.respond(Response::Pick(pick));
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), count);
        assert_eq!(s.st.stack.len(), n);
        if n > 0 {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 41);
        }
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn each_earthbend_creates_a_delay_before_the_watcher_triggers() {
    let mut sc = scene();
    let land = sc.card(A, Battlefield, "Forest");
    for _ in 0..2 {
        sc.card(A, Hand, "Test Valley Path");
    }
    let mut s = Script::new(sc.build());
    for n in 1..=2 {
        s.cast("Test Valley Path").target_object(land).pass_all();
        assert_eq!(s.st.delayed.len(), n);
        assert_eq!(s.st.stack.len(), 1);
        s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + n as i32);
    }
}
#[test]
fn firebending_triggers_at_resolution_including_at_zero() {
    for (keyword, number) in [
        ("2", 2),
        (
            "X:, where X is this creature's power.\nSVar:X:Count$CardPower",
            0,
        ),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(
                &[
                    WATCH,
                    &FLAME
                        .replace("Firebending:2", &format!("Firebending:{keyword}"))
                        .replace("1/1", "0/1"),
                ],
                &[],
            ),
            2356,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 20);
            let watcher = sc.card(p, Battlefield, "Test Four Reader");
            sc.tapped(watcher);
        }
        let attacker = sc.card(A, Battlefield, "Test Valley Flame");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], number);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 41);
    }
}

#[test]
fn waterbend_with_mana_triggers_above_the_paid_activation() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Valley Tide");
    for _ in 0..2 {
        sc.card(A, Battlefield, "Forest");
    }
    let mut s = Script::new(sc.build());
    s.activate("Test Valley Tide")
        .tap("Forest", Green)
        .tap("Forest", Green)
        .pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn waterbend_during_resolution_counts_both_taps_as_one_event() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Valley Flow");
    let first = sc.card(A, Battlefield, "Test Valley Flame");
    let second = sc.card(A, Battlefield, "Test Valley Flame");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Flow")
        .pass_all()
        .pick("accept", |_, o| matches!(o, OptionDesc::PayCost { .. }));
    for source in [first, second] {
        s.pick("waterbend", |_, o| {
            *o == OptionDesc::TapToPay { source, mana: None }
        });
    }
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn unsupported_watchers_remain_blocked() {
    for script in [
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ You | FirstTime$ True"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn declining_an_optional_payment_never_waterbends() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Valley Flow");
    sc.card(A, Battlefield, "Test Valley Flame");
    sc.card(A, Battlefield, "Test Valley Flame");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Flow")
        .pass_all()
        .pick("decline", |_, o| matches!(o, OptionDesc::Decline))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert!(s.st.stack.is_empty());
}

// D-2357. Use different values so that copied or swapped fields are observable.
const MAGE:&str="Name:Test Four Winds
ManaCost:R G W U
Types:Creature Wizard
PT:3/3
K:Firebending:2
T:Mode$ ElementalBend | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Learn | TriggerDescription$ Text.
SVar:Learn:DB$ Draw | SubAbility$ Turn
SVar:Turn:DB$ SetState | Defined$ Self | Mode$ Transform | ConditionCheckSVar$ Done
SVar:Done:Count$AllFourBend.1.0
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test One Wind
ManaCost:no cost
Types:Creature Spirit
PT:5/5
S:Mode$ ReduceCost | ValidCard$ Card | Type$ Spell | Activator$ You | Amount$ 1 | Color$ W U B R G | Description$ Text.
T:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | Execute$ Change | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Change:DB$ SetState | Defined$ Self | Mode$ Transform | RememberChanged$ True | SubAbility$ Heal
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 3 | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Cards
SVar:Cards:DB$ Draw | NumCards$ 2 | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Grow
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Hurt
SVar:Hurt:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ 4 | CounterNum$ 4 | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const GUST: &str = "Name:Test Valley Gust\nManaCost:0\nTypes:Instant\nA:SP$ Airbend | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Valley Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Valley Gift\nManaCost:4 B\nTypes:Artifact\nOracle:Text.";
const C: PlayerId = PlayerId(2);
const FRONT: &str = "Test Four Winds";

fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..40 {
        if s.st.turn.active == p
            && s.st.turn.step == step
            && s.kind() == engine_core::ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            engine_core::ChoiceKind::Priority => s.pass_all(),
            engine_core::ChoiceKind::DeclareAttackers
            | engine_core::ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}

// Firebend before the watcher enters, then waterbend with two creatures.
fn two_bends() -> (Script, engine_core::ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MAGE, FLAME, TIDE, STONE, GUST, BREAK, GIFT], &[]),
        2357,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(
        A,
        Hand,
        &[
            FRONT,
            "Test Valley Path",
            "Test Valley Gust",
            "Test Valley Break",
            "Test Valley Gift",
        ],
    );
    sc.cards(
        A,
        Battlefield,
        &[
            "Forest",
            "Island",
            "Plains",
            "Mountain",
            "Test Valley Tide",
            "Test Valley Gift",
        ],
    );
    let attacker = sc.card(A, Battlefield, "Test Valley Flame");
    sc.card(B, Battlefield, "Test Valley Flame");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    advance(&mut s, A, Step::PostcombatMain);
    s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.cast(FRONT).pay().pass_all();
    let mage = s.find(A, Battlefield, FRONT).unwrap();
    assert_eq!(
        card_model::color_identity(s.st.card_def(mage)),
        card_model::Color::ALL
    );
    assert!(!s.can_cast("Test Valley Gift"));
    s.activate("Test Valley Tide").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.object(mage).face, 0);
    (s, mage)
}

#[test]
fn four_kinds_include_earlier_bends_and_two_waiting_draws_turn_the_source_only_once() {
    let (mut s, mage) = two_bends();
    let hand = s.st.zones.list(Hand, A).len();
    s.cast("Test Valley Path").target("Forest").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let other = s.find(B, Battlefield, "Test Valley Flame").unwrap();
    s.cast("Test Valley Gust").target_object(other).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.object(mage).face, 1);
    s.pass_all();
    assert_eq!(s.st.object(mage).face, 1);
    assert_eq!(s.st.zones.list(Hand, A).len(), hand);
    assert_eq!(engine_core::layers::chars(&s.st, mage).mana_value(), 4);
    assert!(s.can_cast("Test Valley Gift"));
    s.cast("Test Valley Gift").pass_all();
    advance(&mut s, B, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    let mut removed = Script::new(load_json(&save_json(&s.st)).unwrap());
    removed
        .pass()
        .pass()
        .cast("Test Valley Break")
        .target_object(mage)
        .pass_all()
        .pass_all();
    assert_eq!(removed.st.player(A).life, 42);
    assert_eq!(removed.kind(), engine_core::ChoiceKind::Priority);
    s.pass_all();
    let hand = s.st.zones.list(Hand, A).len();
    let mut declined = Script::new(load_json(&save_json(&s.st)).unwrap());
    declined.pick("no", |_, o| *o == OptionDesc::Decline);
    assert_eq!(declined.st.object(mage).face, 1);
    assert_eq!(declined.st.player(A).life, 42);
    assert_eq!(declined.st.zones.list(Hand, A).len(), hand);
    let before = [s.st.player(B).life, s.st.player(C).life];
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.object(mage).face, 0);
    assert_eq!(s.st.player(A).life, 45);
    assert_eq!(s.st.zones.list(Hand, A).len(), hand + 2);
    assert_eq!(
        s.st.object(mage)
            .counters_of(card_model::CounterKind::PlusOne),
        1
    );
    assert_eq!(s.st.player(B).life, before[0] - 4);
    assert_eq!(s.st.player(C).life, before[1] - 4);
}

#[test]
fn turn_boundary_resets_bending_and_source_removal_preserves_the_draw() {
    let (mut s, mage) = two_bends();
    advance(&mut s, B, Step::Upkeep);
    s.pass()
        .pass()
        .cast("Test Valley Path")
        .target("Forest")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(mage).face, 0);
    let other = s.find(B, Battlefield, "Test Valley Flame").unwrap();
    s.pass()
        .pass()
        .cast("Test Valley Gust")
        .target_object(other)
        .pass_all();
    let mut removed = Script::new(load_json(&save_json(&s.st)).unwrap());
    let hand = removed.st.zones.list(Hand, A).len();
    removed
        .pass()
        .pass()
        .cast("Test Valley Break")
        .target_object(mage)
        .pass_all()
        .pass_all();
    assert_eq!(removed.st.zones.list(Hand, A).len(), hand);
    s.pass_all();
    assert_eq!(s.st.object(mage).face, 0);
}

#[test]
fn reject_wrong_history_and_incomplete_or_contradictory_rewards() {
    for bad in [
        MAGE.replace("AllFourBend.1.0", "AllFourBend.0.1"),
        MAGE.replace("CounterNum$ 4", "CounterNum$ 3"),
        MAGE.replace(
            "ConditionPresent$ Card | SubAbility$ Hurt",
            "ConditionPresent$ Creature | SubAbility$ Hurt",
        ),
        MAGE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_catalog_may_not_query_turn_history_without_a_bending_watcher() {
    use card_model::{AbilityDef, CardScript, Trigger};
    let catalog = forge_test_catalog(&[MAGE], &[]);
    let mut script = CardScript {
        verified: true,
        tests: vec!["four".into()],
        card: catalog.get(catalog.find(FRONT).unwrap()).clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    for ability in &mut script.card.abilities {
        if let AbilityDef::Triggered { when, .. } = ability
            && *when == Trigger::YouBend
        {
            *when = Trigger::Scry;
        }
    }
    assert!(
        card_db::validate(&script, card_db::Strictness::Strict)
            .iter()
            .any(|p| p.contains("bending trigger"))
    );
}
