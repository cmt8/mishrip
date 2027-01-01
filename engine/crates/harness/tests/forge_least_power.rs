//! D-2297. See docs/rules-notes/d2297-least-power.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Low Tide";
const ATTACKER:&str = "Name:Test Low Tide
ManaCost:2
Types:Creature Fish
PT:3/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Cull | TriggerDescription$ Text.
SVar:Cull:DB$ Sacrifice | Defined$ TriggeredDefendingPlayer | SacValid$ Creature.leastPowerControlledByTriggeredDefendingPlayer
Oracle:Text.";
const FOX: &str =
    "Name:Test Shore Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/5\nK:Hexproof\nOracle:Hexproof";
const BIG: &str = "Name:Test Shore Beast\nManaCost:3\nTypes:Creature Beast\nPT:3/4\nOracle:";
const SAFE: &str = "Name:Test Shore Dog\nManaCost:1\nTypes:Creature Dog\nPT:1/4\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Tidal Guide\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BATTLE: &str = "Name:Test Tidal Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Surge\nManaCost:no cost\nColors:blue\nTypes:Creature Fish\nPT:2/3\nOracle:Text.";
const KILL: &str = "Name:Test Early Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const GROW: &str = "Name:Test Grow\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +0\nOracle:Text.";
const SIGN: &str = "Name:Test Weather Vane\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[ATTACKER, FOX, BIG, SAFE, WALKER, BATTLE, KILL, GROW, SIGN],
            &[],
        ),
        2297,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Hand, &["Test Early Storm", "Test Weather Vane"]);
    sc.card(B, Hand, "Test Grow");
    let attacker = sc.card(A, Battlefield, NAME);
    (sc, attacker)
}
fn attack(sc: Scenario, attacker: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn a_defending_player_chooses_among_tied_negative_powers_even_after_the_attacker_leaves() {
    for dest in ["player", "walker", "battle"] {
        let (mut sc, attacker) = scene();
        let walker = sc.card(B, Battlefield, "Test Tidal Guide");
        sc.counters(walker, CounterKind::LOYALTY, 3);
        let battle = sc.card(C, Battlefield, "Test Tidal Siege");
        sc.counters(battle, CounterKind::DEFENSE, 5);
        let fox = sc.card(B, Battlefield, "Test Shore Fox");
        let stolen = sc.card(A, Battlefield, "Test Shore Fox");
        sc.st.objects.get_mut(&stolen).unwrap().controller = B;
        for id in [fox, stolen] {
            sc.counters(id, CounterKind::MinusOne, 3);
        }
        let third = sc.card(B, Battlefield, "Test Shore Fox");
        sc.counters(third, CounterKind::MinusOne, 2);
        sc.card(C, Battlefield, "Test Shore Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            text.contains("defending player sacrifices") && text.contains("least power"),
            "{text}"
        );
        s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
        s.pass_all().pick("attack", |_, o| match o {
            OptionDesc::Attack { defender, .. } => dest == "player" && *defender == B,
            OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
                dest == "walker" && *planeswalker == walker
            }
            OptionDesc::AttackBattle { battle: id, .. } => dest == "battle" && *id == battle,
            _ => false,
        });
        s.cast("Test Early Storm")
            .target_object(attacker)
            .pass_all()
            .pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(
            s.options(),
            [fox, stolen].map(|card| OptionDesc::Card { card })
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("minimum", |_, o| *o == OptionDesc::Card { card: stolen });
            assert!(g.st.still_there(fox) && g.st.still_there(third));
            assert!(g.find(A, Graveyard, "Test Shore Fox").is_some());
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}

#[test]
fn a_prohibition_never_promotes_a_stronger_creature() {
    for tie in [false, true] {
        let (mut sc, attacker) = scene();
        let safe = sc.card(B, Battlefield, "Test Shore Dog");
        let other = sc.card(B, Battlefield, "Test Shore Beast");
        let fox = tie.then(|| sc.card(B, Battlefield, "Test Shore Fox"));
        let mut s = attack(sc, attacker);
        s.pass_all();
        if let Some(card) = fox {
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.pick("legal minimum", |_, o| *o == OptionDesc::Card { card });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.still_there(safe) && s.st.still_there(other));
    }
}

#[test]
fn compare_at_resolution_with_tokens_and_retain_the_new_defender_after_removal() {
    for redirect in [false, true] {
        let (mut sc, attacker) = scene();
        let first = sc.card(B, Battlefield, "Test Shore Beast");
        let token = sc.card(B, Battlefield, "Test Shore Beast");
        sc.st.objects.get_mut(&token).unwrap().is_token = true;
        let new = sc.card(C, Battlefield, "Test Shore Fox");
        let mut s = attack(sc, attacker);
        if redirect {
            s.cast("Test Weather Vane")
                .pass_all()
                .target_object(attacker)
                .pass_all()
                .pick("redirect", |_, o| *o == OptionDesc::Accept)
                .pick("new attack", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker,
                        defender: C,
                    }
                })
                .cast("Test Early Storm")
                .target_object(attacker)
                .pass_all();
        } else {
            s.pass().cast("Test Grow").target_object(first).pass_all();
        }
        s.pass_all();
        let (defender, card) = if redirect { (C, new) } else { (B, token) };
        assert_eq!((s.who(), s.kind()), (defender, ChoiceKind::Sacrifice));
        assert_eq!(s.options(), [OptionDesc::Card { card }]);
        s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card });
        assert!(!s.st.still_there(card));
        assert!(s.st.still_there(first));
    }
}

#[test]
fn reject_different_players_amounts_and_unbound_sacrifices() {
    assert!(
        forge_test_blockers(ATTACKER).is_empty(),
        "{:?}",
        forge_test_blockers(ATTACKER)
    );
    for bad in [
        ATTACKER.replace("Defined$ TriggeredDefendingPlayer", "Defined$ Player"),
        ATTACKER.replace(
            "leastPowerControlledByTriggeredDefendingPlayer",
            "leastPowerControlledByYou",
        ),
        ATTACKER.replace("DB$ Sacrifice", "DB$ Sacrifice | Amount$ 2"),
        ATTACKER.replace("DB$ Sacrifice", "DB$ Sacrifice | Optional$ True"),
        ATTACKER.replace("Card.Self", "Creature.YouCtrl"),
        ATTACKER.replace("Execute$ Cull", "OptionalDecider$ You | Execute$ Cull"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
