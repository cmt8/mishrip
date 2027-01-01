//! D-1644. See docs/rules-notes/d1644-defender-hand-attacker.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    layers::controller_of,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Mask Raider";
const SIGN: &str = "Name:Test Faulty Compass\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";
const RAIDER: &str = "Name:Test Mask Raider\nManaCost:3 U\nTypes:Creature Human\nPT:1/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Recruit | TriggerDescription$ Text.\n\
 SVar:Recruit:DB$ ChangeZone | DefinedPlayer$ TriggeredDefendingPlayer | Chooser$ You | Origin$ Hand | Destination$ Battlefield | ChangeNum$ 1 | ChangeType$ Creature | Tapped$ True | GainControl$ True | Attacking$ DefendingPlayer & Valid Planeswalker.ControlledBy DefendingPlayer | RememberChanged$ True | SubAbility$ Delay\n\
 SVar:Delay:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Player | RememberObjects$ RememberedLKI | Execute$ Leave | SubAbility$ Clean | TriggerDescription$ Text.\n\
 SVar:Leave:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Whenever this creature attacks, look at defending player's hand. You may put a creature card from it onto the battlefield under your control tapped and attacking that player or a planeswalker they control. Return that creature to its owner's hand at the beginning of the next end step.";
const GUARD: &str = "Name:Test Sun Guard\nManaCost:1\nTypes:Creature Warrior\nPT:2/2\nK:Defender\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const GUIDE: &str = "Name:Test Mist Guide\nManaCost:3\nTypes:Legendary Planeswalker Guide\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Morning Clash\nManaCost:0\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Noon Guard\nManaCost:no cost\nColors:red\nTypes:Creature Giant\nPT:5/5\nOracle:Text.";
const KILL: &str = "Name:Test Early Frost\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Cold Gate\nManaCost:3\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn scene(name: &str, ward: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RAIDER, GUARD, GUIDE, SIEGE, KILL, WARD, SIGN], &[]),
        1644,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Morning Clash",
            "Test Early Frost",
            "Test Faulty Compass",
        ],
    );
    sc.card(B, Hand, "Forest");
    sc.card(B, Hand, name);
    sc.card(C, Hand, "Test Sun Guard");
    let raider = sc.card(A, Battlefield, NAME);
    if ward {
        sc.card(C, Battlefield, "Test Cold Gate");
    }
    let walker = sc.card(B, Battlefield, "Test Mist Guide");
    let other = sc.card(C, Battlefield, "Test Mist Guide");
    for id in [walker, other] {
        sc.counters(id, CounterKind::LOYALTY, 5);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(raider)).join(" ");
    assert!(
        text.contains("look at defending player's hand")
            && text.contains("planeswalker they control")
            && text.contains("next end step"),
        "{text}"
    );
    s.cast("Test Morning Clash")
        .pass_all()
        .pick("protect", |_, o| *o == OptionDesc::Player { player: B });
    let battle = s.find(A, Battlefield, "Test Morning Clash").unwrap();
    s.pass_all().pass_all();
    (s, raider, walker, battle)
}

fn end(s: &mut Script) {
    for _ in 0..24 {
        if s.st.turn.step == Step::End {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("no end step");
}

#[test]
fn an_attack_on_a_player_walker_or_siege_can_borrow_only_from_that_defender() {
    for attack in 0..3 {
        let (mut s, attacker, planeswalker, battle) = scene("Test Sun Guard", false);
        let option = match attack {
            0 => OptionDesc::Attack {
                attacker,
                defender: B,
            },
            1 => OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
            },
            _ => OptionDesc::AttackBattle { attacker, battle },
        };
        s.pick("attack", |_, o| *o == option);
        s.cast("Test Early Frost")
            .target_object(attacker)
            .pass_all()
            .pass_all();
        let card = s.find(B, Hand, "Test Sun Guard").unwrap();
        assert_eq!(
            (s.kind(), s.who()),
            (
                ChoiceKind::ChooseFrom {
                    owner: B,
                    zone: Hand
                },
                A
            )
        );
        assert_eq!(s.options(), [OptionDesc::Card { card }]);
        assert_eq!(player_view(&s.st, A).revealed.len(), 2);
        assert!(player_view(&s.st, C).revealed.is_empty());
        s.respond(Response::Pick(vec![0]));
        let attacker = s.find(B, Battlefield, "Test Sun Guard").unwrap();
        assert_eq!(controller_of(&s.st, attacker), A);
        assert!(s.st.object(attacker).tapped);
        assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker });
        assert_eq!(s.options().len(), 2);
        let direct = OptionDesc::Attack {
            attacker,
            defender: B,
        };
        let walker = OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        };
        assert!(s.options().contains(&direct) && s.options().contains(&walker));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("defend", |_, o| {
                *o == if attack == 1 {
                    direct.clone()
                } else {
                    walker.clone()
                }
            });
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.delayed[0].objects, [attacker]);
            end(g);
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.player(B).life, if attack == 1 { 38 } else { 40 });
            assert_eq!(
                g.st.object(planeswalker).counters_of(CounterKind::LOYALTY),
                if attack == 1 { 5 } else { 3 }
            );
            g.pass_all();
            assert!(g.find(B, Hand, "Test Sun Guard").is_some());
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_miss_and_a_decline_keep_the_hand_private() {
    let mut views = vec![];
    let mut streams = vec![];
    for name in ["Test Sun Guard", "Swamp"] {
        let (mut s, attacker, _, _) = scene(name, false);
        let before = s.st.clone();
        let n = s.events.len();
        s.pick("direct", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
        assert_eq!(s.options().len(), usize::from(name == "Test Sun Guard"));
        assert_eq!(player_view(&s.st, A).revealed.len(), 2);
        views.push(player_view(&s.st, C));
        s.respond(Response::Pick(vec![]));
        assert!(s.st.delayed.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
        streams.push(EventView::new(&before, Seat::Player(C)).redact(&s.events[n..]));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}

#[test]
fn a_changed_attack_updates_the_hand_and_the_attack_destinations() {
    let (mut s, attacker, _, _) = scene("Forest", false);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    })
    .cast("Test Faulty Compass")
    .pass_all()
    .target_object(attacker)
    .pass_all()
    .pick("redirect", |_, o| *o == OptionDesc::Accept)
    .pick("new defender", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    })
    .cast("Test Early Frost")
    .target_object(attacker)
    .pass_all()
    .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: C,
            zone: Hand
        }
    );
    s.respond(Response::Pick(vec![0]));
    let attacker = s.find(C, Battlefield, "Test Sun Guard").unwrap();
    assert!(s.options().contains(&OptionDesc::Attack {
        attacker,
        defender: C
    }));
    assert!(!s.options().contains(&OptionDesc::Attack {
        attacker,
        defender: B
    }));
}

#[test]
fn a_replaced_entry_never_attacks_or_returns() {
    let (mut s, attacker, _, _) = scene("Test Sun Guard", true);
    s.pick("direct", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    })
    .pass_all()
    .respond(Response::Pick(vec![0]));
    assert!(s.find(B, Exile, "Test Sun Guard").is_some());
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
}

#[test]
fn reject_mismatched_roles_attack_options_and_delays() {
    for bad in [
        RAIDER.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        RAIDER.replace("Chooser$ You", "Chooser$ Opponent"),
        RAIDER.replace("Tapped$ True", "Tapped$ False"),
        RAIDER.replace("Attacking$ DefendingPlayer", "Attacking$ Player"),
        RAIDER.replace("ValidPlayer$ Player", "ValidPlayer$ You"),
        RAIDER.replace("Destination$ Hand", "Destination$ Graveyard"),
        RAIDER.replace("You may put", "Put"),
        RAIDER.replace("RememberChanged$ True", "RememberChanged$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
