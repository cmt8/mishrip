//! D-1627. See docs/rules-notes/d1627-graveyard-life-limit.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Mirror Crane\nManaCost:2\nTypes:Creature Bird\nPT:2/3\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.Other+YouCtrl | TargetMin$ 0 | TargetMax$ 1 | CounterType$ P1P1 | CounterNum$ X | SubAbility$ Return\n\
SVar:Return:DB$ ChangeZone | ValidTgts$ Creature.cmcLEY+YouOwn | TargetMin$ 0 | TargetMax$ 1 | Origin$ Graveyard | Destination$ Battlefield\n\
SVar:X:Count$LifeYouGainedThisTurn\nSVar:Y:Count$LifeYouLostThisTurn\n\
Oracle:At the beginning of your end step, put a +1/+1 counter on up to one other target creature you control for each life you gained this turn. Return up to one target creature card with mana value no greater than the life you lost this turn from your graveyard to the battlefield.";
const FOX: &str = "Name:Test Mirror Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const DOG: &str = "Name:Test Mirror Dog\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Mirror Gull\nManaCost:3\nTypes:Creature Bird\nPT:3/3\nOracle:";
const GAIN: &str = "Name:Test Mirror Rise\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Mirror Fall\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Mirror Smash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(lose: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, DOG, BIRD, GAIN, LOSE, KILL], &[]),
        1627,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Mirror Rise",
            "Test Mirror Rise",
            "Test Mirror Fall",
            "Test Mirror Smash",
        ],
    );
    let host = sc.card(A, Battlefield, "Test Mirror Crane");
    let ally = sc.card(A, Battlefield, "Test Mirror Gull");
    sc.card(B, Battlefield, "Test Mirror Fox");
    let free = sc.card(A, Graveyard, "Test Mirror Fox");
    let dog = sc.card(A, Graveyard, "Test Mirror Dog");
    sc.card(A, Graveyard, "Test Mirror Gull");
    sc.card(B, Graveyard, "Test Mirror Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("life you gained this turn") && text.contains("life you lost this turn"),
        "{text}"
    );
    if lose {
        s.cast("Test Mirror Fall").pay().pass_all();
    }
    s.cast("Test Mirror Rise").pay().pass_all().pass_all();
    assert_eq!(s.options(), [target(ally)]);
    (s, ally, free, dog)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn independent_life_totals_and_independent_optional_targets() {
    for grow in [false, true] {
        for raise in [false, true] {
            let (mut s, ally, free, dog) = scene(true);
            if grow {
                s.target_object(ally);
            } else {
                s.respond(Response::Pick(vec![]));
            }
            assert_eq!(s.options(), [target(free), target(dog)]);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut saved] {
                if raise {
                    g.target_object(dog);
                } else {
                    g.respond(Response::Pick(vec![]));
                }
                g.cast("Test Mirror Rise").pay().pass_all().pass_all();
                assert_eq!(
                    g.st.object(ally).counters_of(PlusOne),
                    if grow { 6 } else { 0 }
                );
                assert_eq!(g.find(A, Battlefield, "Test Mirror Dog").is_some(), raise);
                assert!(g.st.still_there(free));
            }
            assert_eq!(&s.events[mark..], saved.events);
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
            assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
        }
    }
}

#[test]
fn zero_qualifies_on_no_loss_and_a_legal_second_target_still_returns() {
    let (mut s, ally, free, dog) = scene(false);
    s.target_object(ally);
    assert_eq!(s.options(), [target(free)]);
    s.target_object(free)
        .cast("Test Mirror Smash")
        .target_object(ally)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.still_there(dog));
    assert!(s.find(A, Battlefield, "Test Mirror Fox").is_some());
}

#[test]
fn reject_unbound_amounts_wrong_ownership_and_multiple_limited_cards() {
    for bad in [
        HOST.replace("SVar:Y:", "SVar:Other:"),
        HOST.replace("YouOwn", "OppOwn"),
        HOST.replace("Count$LifeYouLostThisTurn", "Count$LifeYouLostLastTurn"),
        HOST.replace("TargetMax$ 1 | Origin", "TargetMax$ 2 | Origin"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
