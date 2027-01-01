//! D-698. Count every vote in ballot order, including optional additional votes.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    decision::VoteWord::{self, *},
    events::Event,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOKENS: &[(&str, &str)] = &[
    (
        "c_a_clue_draw",
        "Name:Test Paper Clue\nManaCost:no cost\nTypes:Artifact Clue\nOracle:Text.",
    ),
    (
        "c_a_treasure_sac",
        "Name:Test Copper Token\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:Text.",
    ),
    (
        "w_1_1_soldier",
        "Name:Test Standing Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:Text.",
    ),
];
const POST: &str = "Name:Test Inspector\nManaCost:0\nTypes:Creature Rogue\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Vote | TriggerDescription$ Text.\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Vote | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Vote:DB$ Vote | Defined$ Player | Choices$ A,B | StoreVoteNum$ True\n\
SVar:A:DB$ Investigate | Defined$ You | Num$ VoteNum\n\
SVar:B:DB$ Token | TokenAmount$ VoteNum | TokenScript$ c_a_treasure_sac | TokenOwner$ You\n\
S:Mode$ Continuous | Affected$ You | AdditionalOptionalVote$ 1 | Description$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Assembly Dues\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Vote | Defined$ Player | Choices$ Toll,Price | StoreVoteNum$ True | SpellDescription$ Text.\n\
SVar:Toll:DB$ Sacrifice | Defined$ Opponent | SacValid$ Creature | Amount$ VoteNum\n\
SVar:Price:DB$ Discard | Defined$ Opponent | NumCards$ VoteNum | Mode$ TgtChoose\nOracle:Text.";
const FOX: &str = "Name:Test Assembly Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const KILL: &str = "Name:Test Eviction\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn entered(first: &str, second: &str) -> String {
    format!(
        "Name:Test Town Herald\nManaCost:0\nTypes:Creature Human\nPT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Call | TriggerDescription$ Text.\nSVar:Call:DB$ Vote | Defined$ Player | Choices$ Red,Blue | StoreVoteNum$ True\nSVar:Red:DB$ {first}\nSVar:Blue:DB$ {second}\nOracle:Text."
    )
}
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[script, FOX, KILL], TOKENS),
        698,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn vote(s: &mut Script, p: PlayerId, w: VoteWord) {
    assert_eq!(s.who(), p);
    s.pick("vote", |_, o| *o == OptionDesc::Vote { word: w });
}
fn count(s: &Script, name: &str) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == name)
        .count()
}
fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn both_tallies_pay_out_with_separate_investigations_before_treasures() {
    let mut sc = scene(POST);
    sc.card(A, Hand, "Test Inspector");
    let mut s = Script::new(sc.build());
    s.cast("Test Inspector").pass_all().pass_all();
    vote(&mut s, A, Evidence);
    assert_eq!(s.kind(), ChoiceKind::Vote { optional: true });
    vote(&mut s, A, Bribery);
    vote(&mut s, B, Evidence);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        vote(g, C, Bribery);
        assert_eq!(count(g, "Test Paper Clue"), 2);
        assert_eq!(count(g, "Test Copper Token"), 2);
        assert_eq!(
            g.count(|e| matches!(e, Event::Investigated { player: A, .. })),
            2
        );
        let sequence: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::TokenCreated {
                    controller: A,
                    object,
                    ..
                } => Some(g.name(*object)),
                _ => None,
            })
            .collect();
        assert_eq!(
            sequence,
            [
                "Test Paper Clue",
                "Test Paper Clue",
                "Test Copper Token",
                "Test Copper Token"
            ]
        );
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_departed_source_loses_its_bonus_vote_but_the_vote_still_happens() {
    let mut sc = scene(POST);
    sc.cards(A, Hand, &["Test Inspector", "Test Eviction"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Inspector")
        .pass_all()
        .cast("Test Eviction")
        .target("Test Inspector")
        .pass_all()
        .pass_all();
    for p in [A, B, C] {
        vote(&mut s, p, Bribery);
    }
    assert_eq!(count(&s, "Test Paper Clue"), 0);
    assert_eq!(count(&s, "Test Copper Token"), 3);
    assert_eq!(s.count(|e| matches!(e, Event::Investigated { .. })), 0);
}
#[test]
fn the_combat_damage_ability_starts_a_fresh_vote() {
    let mut sc = scene(POST);
    let id = sc.card(A, Battlefield, "Test Inspector");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    for _ in 0..24 {
        if s.kind() != ChoiceKind::Priority {
            break;
        }
        s.pass();
    }
    assert_eq!(s.kind(), ChoiceKind::Vote { optional: false });
    vote(&mut s, A, Evidence);
    s.pick("decline extra", |_, o| *o == OptionDesc::Decline);
    for p in [B, C] {
        vote(&mut s, p, Evidence);
    }
    assert_eq!(count(&s, "Test Paper Clue"), 3);
    assert_eq!(count(&s, "Test Copper Token"), 0);
}

#[test]
fn each_multiplier_and_scope_is_applied_to_its_own_total() {
    let strength = entered(
        "PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ VoteNum",
        "Token | TokenAmount$ VoteNum | TokenScript$ w_1_1_soldier | TokenOwner$ You",
    );
    let profit = entered(
        "Token | TokenAmount$ SVar$VoteNum/Times.2 | TokenScript$ c_a_treasure_sac | TokenOwner$ You",
        "PutCounterAll | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ VoteNum",
    );
    let harvest = entered(
        "PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ SVar$VoteNum/Times.2",
        "GainLife | LifeAmount$ SVar$VoteNum/Times.3 | Defined$ You",
    );
    for (card, x, y) in [
        (&strength, Strength, Numbers),
        (&profit, Profit, Security),
        (&harvest, Sprout, Harvest),
    ] {
        let mut sc = scene(card);
        sc.card(A, Hand, "Test Town Herald");
        let own = sc.card(A, Battlefield, "Test Assembly Fox");
        let other = sc.card(B, Battlefield, "Test Assembly Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Town Herald").pass_all().pass_all();
        vote(&mut s, A, x);
        vote(&mut s, B, y);
        vote(&mut s, C, x);
        let source = s.find(A, Battlefield, "Test Town Herald").unwrap();
        assert_eq!(counters(&s, other), 0);
        assert_eq!(counters(&s, own), u32::from(x == Profit));
        match x {
            Strength => {
                assert_eq!(counters(&s, source), 2);
                assert_eq!(count(&s, "Test Standing Token"), 1);
            }
            Profit => {
                assert_eq!(counters(&s, source), 1);
                assert_eq!(count(&s, "Test Copper Token"), 4);
            }
            Sprout => {
                assert_eq!(counters(&s, source), 4);
                assert_eq!(s.st.player(A).life, 43);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn sacrifices_precede_discards_and_neither_affects_the_controller() {
    let mut sc = scene(TAX);
    let own = sc.card(A, Battlefield, "Test Assembly Fox");
    let his = sc.card(B, Battlefield, "Test Assembly Fox");
    let hers = sc.card(C, Battlefield, "Test Assembly Fox");
    sc.cards(A, Hand, &["Test Assembly Dues", "Mountain"]);
    sc.cards(B, Hand, &["Plains", "Island", "Forest"]);
    sc.card(C, Hand, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Assembly Dues").pass_all();
    vote(&mut s, A, Death);
    vote(&mut s, B, Taxes);
    vote(&mut s, C, Taxes);
    for _ in 0..8 {
        if s.kind() == ChoiceKind::Priority {
            break;
        }
        let engine_core::Primitive::PickN { min, .. } = s.decision().prim else {
            panic!()
        };
        assert!(min > 0);
        if s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::Card{card} if s.name(*card)!="Test Assembly Fox"))
        {
            assert!(!s.st.still_there(his) && !s.st.still_there(hers));
        }
        s.respond(Response::Pick((0..min).collect()))
            .keep_graveyard_order();
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.still_there(own));
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.st.zones.list(Hand, B).len(), 1);
    assert!(s.st.zones.list(Hand, C).is_empty());
}

#[test]
fn reject_secret_votes_wrong_tokens_and_unimplemented_effects() {
    for bad in [
        POST.replace("StoreVoteNum$ True", "StoreVoteNum$ True | Secretly$ True"),
        POST.replace("c_a_treasure_sac", "c_a_food_sac"),
        POST.replace("Num$ VoteNum", "Num$ 3"),
        TAX.replace("Defined$ Opponent", "Defined$ You"),
        TAX.replace("Mode$ TgtChoose", "Mode$ Random"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
