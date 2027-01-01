//! D-1555. Resolve a private hand choice separately for each damaged player.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Glass Gate\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.Fox+YouCtrl | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Put\n\
 SVar:Put:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChoiceZone$ Hand | Amount$ 1 | ChangeType$ Permanent.cmcLEX+YouCtrl | ChangeNum$ 1 | AILogic$ BestCard\n\
 SVar:X:TriggerCount$DamageAmount\nOracle:Text.";
const FOX: &str = "Name:Test Glass Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const LION: &str = "Name:Test Glass Lion\nManaCost:4\nTypes:Creature Cat\nPT:4/4\nOracle:";
const BIG: &str = "Name:Test Glass Ox\nManaCost:5\nTypes:Creature Ox\nPT:5/5\nOracle:";
const SPELL: &str = "Name:Test Glass Charm\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FOX, LION, BIG, SPELL], &[]),
        1555,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Glass Gate");
    sc.card(B, Hand, "Test Glass Fox");
    sc
}
fn attack(sc: Scenario, attackers: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &(attacker, defender) in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass_all().pass_all();
    s
}
#[test]
fn each_recipient_gets_a_separate_limit_from_matching_damage_only() {
    let mut sc = scene();
    let attackers = sc.cards(
        A,
        Battlefield,
        &[
            "Test Glass Fox",
            "Test Glass Fox",
            "Test Glass Lion",
            "Test Glass Fox",
        ],
    );
    let hand = sc.cards(
        A,
        Hand,
        &[
            "Test Glass Fox",
            "Test Glass Lion",
            "Test Glass Ox",
            "Test Glass Charm",
            "Island",
        ],
    );
    let mut s = attack(
        sc,
        &[
            (attackers[0], B),
            (attackers[1], B),
            (attackers[2], B),
            (attackers[3], C),
        ],
    );
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Glass Gate").unwrap())).join(" ");
    assert!(
        text.contains(
            "mana value less than or equal to the amount of that damage dealt to that player"
        ),
        "{text}"
    );
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (32, 38));
    s.respond(Response::Order(vec![1, 0])).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let mut sizes = Vec::new();
        for _ in 0..2 {
            assert_eq!((g.kind(), g.who()), (ChoiceKind::ChooseCards, A));
            assert!(player_view(&g.st, B).decision.is_none());
            let mut ids = g
                .options()
                .iter()
                .map(|o| match o {
                    OptionDesc::Card { card } => *card,
                    _ => panic!("{o:?}"),
                })
                .collect::<Vec<_>>();
            ids.sort();
            assert!(
                ids == [hand[0], hand[4]] || ids == [hand[0], hand[1], hand[4]],
                "{ids:?}"
            );
            sizes.push(ids.len());
            if ids.contains(&hand[1]) {
                g.pick("lion", |_, o| *o == OptionDesc::Card { card: hand[1] });
            } else {
                g.respond(Response::Pick(vec![]));
            }
            if !g.st.stack.is_empty() {
                g.pass_all();
            }
        }
        sizes.sort();
        assert_eq!(sizes, [2, 3]);
        assert_eq!(g.st.zones.list(Hand, A).len(), 4);
        assert!(g.find(A, Hand, "Test Glass Lion").is_none());
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.name(id) == "Test Glass Lion")
                .count(),
            2
        );
        assert!(g.st.player(A).cast_this_turn.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn nonqualifying_damage_does_not_offer_a_card() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, "Test Glass Lion");
    sc.card(A, Hand, "Test Glass Fox");
    let s = attack(sc, &[(cat, B)]);
    assert_eq!(s.st.player(B).life, 36);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_conflicts_in_the_choice_annotations_and_unbound_damage() {
    for bad in [
        WATCH.replace("ChoiceZone$ Hand", "ChoiceZone$ Graveyard"),
        WATCH.replace("Amount$ 1", "Amount$ 2"),
        WATCH.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        WATCH.replace("TriggerCount$DamageAmount", "TriggerCount$Unrelated"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
