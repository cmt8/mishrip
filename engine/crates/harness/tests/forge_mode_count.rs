//! How many modes may be chosen, decided as the spell is cast (D-111): "Choose one. If you
//! control a commander as you cast this spell, you may choose both instead." Invented cards
//! in Forge's format. Rules text: docs/rules-notes/d111-modes-and-life.md (CR 700.2,
//! 700.2a, 700.2g, 601.2b, 903.3d).

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const WILL: &str = "Name:Test Will\nManaCost:1 W\nTypes:Instant\n\
    A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Y GE1.2.1 | Choices$ DBDraw,DBGain | AdditionalDescription$ If you control a commander as you cast this spell, you may choose both.\n\
    SVar:DBDraw:DB$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\n\
    SVar:Y:Count$Valid Card.IsCommander+YouCtrl\n\
    Oracle:Choose one. If you control a commander as you cast this spell, you may choose both instead.\\n• Draw a card.\\n• You gain 3 life.";

const CAPTAIN: &str =
    "Name:Test Will Captain\nManaCost:W\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";

const BOUNCE: &str = "Name:Test Bounce\nManaCost:U\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | TgtPrompt$ Text | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\n\
    Oracle:Return target creature to its owner's hand.";

fn scenario(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WILL, CAPTAIN, BOUNCE], &[]),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

/// Cast the Will and answer up to the choice of modes; the most modes it may have then.
fn modes_offered(s: &mut Script) -> usize {
    s.cast("Test Will");
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    match &s.decision().prim {
        Primitive::PickN { min, max } => {
            assert_eq!(*min, 1);
            *max
        }
        p => panic!("{p:?}"),
    }
}

fn pick_modes(s: &mut Script, n: usize) {
    let picks: Vec<usize> = s
        .options()
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o, OptionDesc::Mode { .. }))
        .map(|(i, _)| i)
        .take(n)
        .collect();
    s.respond(Response::Pick(picks));
}

// CR 601.2b, 700.2a: the modes are announced as the spell is cast; CR 903.3d: "controlling a
// commander" is a commander on the battlefield under your control. With one, both modes may
// be chosen; without one — or with only an opponent's — one.
#[test]
fn cr_601_2b_how_many_modes_as_you_cast_it() {
    let mut sc = scenario(1);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.card(P0, Zone::Hand, "Test Will");
    sc.commander(P0, Zone::Battlefield, "Test Will Captain");
    let mut s = Script::new(sc.build());
    assert_eq!(modes_offered(&mut s), 2);

    let mut sc = scenario(2);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.card(P0, Zone::Hand, "Test Will");
    sc.card(P0, Zone::Battlefield, "Test Will Captain");
    sc.commander(P1, Zone::Battlefield, "Test Will Captain");
    let mut s = Script::new(sc.build());
    assert_eq!(
        modes_offered(&mut s),
        1,
        "a legendary creature, an opponent's commander"
    );
}

// CR 700.2a: the number is decided as it is cast — the commander leaving the battlefield in
// response changes nothing; both modes happen.
#[test]
fn cr_700_2a_decided_as_it_is_cast() {
    let mut sc = scenario(3);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Will", "Test Bounce"]);
    let captain = sc.commander(P0, Zone::Battlefield, "Test Will Captain");
    let mut s = Script::new(sc.build());
    let (life0, hand0) = (s.st.player(P0).life, s.st.zones.hands[0].len());
    assert_eq!(modes_offered(&mut s), 2);
    pick_modes(&mut s, 2);
    s.pay();
    s.cast("Test Bounce").target_object(captain).pay();
    // (Answering anything else with the least it allows: the commander may go to the
    // command zone instead, CR 903.9b.)
    for _ in 0..50 {
        if s.st.stack.is_empty() {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            let r = match &s.decision().prim {
                Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
                Primitive::PickNumber { min, .. } => Response::Number(*min),
                Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
            };
            s.respond(r);
        }
    }
    assert!(s.st.stack.is_empty());
    assert!(
        !s.st.zones.battlefield.contains(&captain),
        "it left in response"
    );
    assert_eq!(s.st.player(P0).life, life0 + 3);
    // The Will and the Bounce left the hand; the draw mode happened too.
    let captain_back = usize::from(s.find(P0, Zone::Hand, "Test Will Captain").is_some());
    assert_eq!(s.st.zones.hands[0].len(), hand0 - 2 + 1 + captain_back);
}

#[test]
fn its_text_and_what_stays_blocked() {
    let cat = forge_test_catalog(&[WILL], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Will").unwrap()));
    assert_eq!(
        text,
        [
            "Choose one. If you control a commander as you cast this spell, you may choose both \
          instead. • Draw a card. • You gain 3 life."
        ]
    );
    // Fewer modes when it holds, or a count of no fixed shape.
    let fewer = WILL.replace("GE1.2.1", "GE1.1.2");
    assert!(
        forge_test_blockers(&fewer)
            .iter()
            .any(|b| b == "Charm:variable-count fewer")
    );
    let kicked = WILL.replace("Count$Compare Y GE1.2.1", "Count$Kicked.2.1");
    assert!(
        forge_test_blockers(&kicked)
            .iter()
            .any(|b| b.starts_with("Charm:variable-count Count$Kicked"))
    );
}

/// "{T}: Add {W}. If that mana is spent on a spell, that spell can't be countered." (D-110: a
/// rider, so which {W} pays is the player's choice.)
const SHRINE: &str = "Name:Test Instant Shrine\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ W | AddsNoCounter$ True | SpellDescription$ Add {W}. That spell can't be countered.\n\
    Oracle:{T}: Add {W}. If that mana is spent on a spell, that spell can't be countered.";

// CR 601.2b before 601.2g–h: the modes (and how many may be chosen) are announced before the
// total cost is determined and paid; with rider and plain {W} floating, which pays is
// asked (D-110's `SpendMana`) only after the modes are chosen. (Three {W} float for {1}{W}.)
#[test]
fn cr_601_2b_the_modes_before_the_mana_spent() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WILL, CAPTAIN, SHRINE], &[]),
        4,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Test Instant Shrine"],
    );
    sc.card(P0, Zone::Hand, "Test Will");
    sc.commander(P0, Zone::Battlefield, "Test Will Captain");
    let mut s = Script::new(sc.build());
    s.tap("Test Instant Shrine", engine_core::mana::ManaType::White);
    // Three {W} floating for a {1}{W} spell: which two pay is a choice.
    s.tap("Plains", engine_core::mana::ManaType::White);
    s.tap("Plains", engine_core::mana::ManaType::White);
    s.cast("Test Will");
    assert_eq!(s.kind(), ChoiceKind::ChooseModes, "modes first");
    pick_modes(&mut s, 2);
    let mut asked_spend = false;
    for _ in 0..10 {
        match s.kind() {
            ChoiceKind::SpendMana { .. } => {
                asked_spend = true;
                let Primitive::Allocate { total, per_max, .. } = s.decision().prim.clone() else {
                    panic!("an allocation")
                };
                let mut left = total;
                let a: Vec<u32> = per_max
                    .iter()
                    .map(|&m| {
                        let take = m.min(left);
                        left -= take;
                        take
                    })
                    .collect();
                s.respond(Response::Allocate(a));
            }
            ChoiceKind::Priority => break,
            _ => {
                s.pay();
            }
        }
    }
    assert!(asked_spend, "which {{W}} pays was asked after the modes");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].modes, vec![0, 1], "both modes stayed chosen");
}
