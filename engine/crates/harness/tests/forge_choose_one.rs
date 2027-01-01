//! A choice made as a spell or ability resolves (D-113, Forge `GenericChoice`): "you choose:
//! …, or …", "target opponent chooses: …". Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d113-choose-one.md (CR 608.2c, 608.2d, 700.2, 700.2a, 101.4).

use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const FORK: &str = "Name:Test Fork Road\nManaCost:U\nTypes:Instant\n\
    A:SP$ GenericChoice | Choices$ DBDraw,DBGain | ShowChoice$ True | SpellDescription$ Draw a card or gain 3 life.\n\
    SVar:DBDraw:DB$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\n\
    Oracle:Draw a card or gain 3 life.";

const TORMENT: &str = "Name:Test Choice Torment\nManaCost:B\nTypes:Sorcery\n\
    A:SP$ GenericChoice | ValidTgts$ Opponent | Choices$ DBLose,DBDraw | SpellDescription$ Target opponent loses 3 life or you draw two cards. That player chooses.\n\
    SVar:DBLose:DB$ LoseLife | Defined$ Targeted | LifeAmount$ 3 | SpellDescription$ That player loses 3 life.\n\
    SVar:DBDraw:DB$ Draw | NumCards$ 2 | SpellDescription$ You draw two cards.\n\
    Oracle:Target opponent loses 3 life or you draw two cards. That player chooses.";

fn scenario(cards: &[&str], seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        seed,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn texts(s: &Script) -> Vec<String> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Instruction { text, .. } => text.clone(),
            o => panic!("{o:?}"),
        })
        .collect()
}

fn pick(s: &mut Script, text: &str) {
    let i = texts(s).iter().position(|t| t == text).expect(text);
    s.respond(Response::Pick(vec![i]));
}

/// Pass until the next decision that isn't priority.
fn to_choice(s: &mut Script) {
    for _ in 0..20 {
        if s.kind() != ChoiceKind::Priority {
            return;
        }
        s.pass();
    }
    panic!("no choice came");
}

// CR 608.2d: a choice the effect offers is announced as the effect is applied — not as the
// spell is cast (no modes are asked, CR 700.2a). The controller chooses between the two;
// only the chosen one happens. The choice is announced: the other player's view of the events
// names it.
#[test]
fn cr_608_2d_you_choose_as_it_resolves() {
    for (choice, gained, drew) in [("You gain 3 life.", 3, 0), ("Draw a card.", 0, 1)] {
        let mut sc = scenario(&[FORK], 1);
        sc.card(P0, Zone::Battlefield, "Island");
        sc.card(P0, Zone::Hand, "Test Fork Road");
        let st0 = sc.build();
        let mut s = Script::new(st0.clone());
        let (life0, hand0) = (s.st.player(P0).life, s.st.zones.hands[0].len());
        s.cast("Test Fork Road").pay();
        assert_eq!(
            s.kind(),
            ChoiceKind::Priority,
            "nothing chosen as it is cast"
        );
        to_choice(&mut s);
        let object = s.st.stack.last().unwrap().id;
        assert_eq!(s.kind(), ChoiceKind::ChooseOne { object });
        assert_eq!(s.who(), P0);
        assert!(matches!(
            s.decision().prim,
            Primitive::PickN { min: 1, max: 1 }
        ));
        assert_eq!(texts(&s), ["Draw a card.", "You gain 3 life."]);
        pick(&mut s, choice);
        assert_eq!(s.st.player(P0).life, life0 + gained);
        assert_eq!(s.st.zones.hands[0].len(), hand0 - 1 + drew);
        let mut theirs = EventView::new(&st0, Seat::Player(P1));
        assert!(
            theirs.redact(&s.events).iter().any(|e| matches!(
                e,
                Event::InstructionChosen { player, text, .. } if *player == P0 && text == choice
            )),
            "the opponent is told what was chosen"
        );
    }
    let cat = forge_test_catalog(&[FORK], &[]);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Fork Road").unwrap())),
        ["You choose: draw a card, or you gain 3 life."]
    );
}

// CR 608.2d: the effect may offer the choice to another player — here the spell's target
// (chosen as it was cast, CR 601.2c); "that player" in an option is that target.
#[test]
fn cr_608_2d_target_opponent_chooses() {
    for lose in [true, false] {
        let mut sc = scenario(&[TORMENT], 2);
        sc.card(P0, Zone::Battlefield, "Swamp");
        sc.card(P0, Zone::Hand, "Test Choice Torment");
        let mut s = Script::new(sc.build());
        let (life1, hand0) = (s.st.player(P1).life, s.st.zones.hands[0].len());
        s.cast("Test Choice Torment").target_player(P1).pay();
        to_choice(&mut s);
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert_eq!(s.who(), P1, "the target chooses");
        if lose {
            pick(&mut s, "Target opponent loses 3 life.");
            assert_eq!(s.st.player(P1).life, life1 - 3);
            assert_eq!(s.st.zones.hands[0].len(), hand0 - 1);
        } else {
            pick(&mut s, "Draw two cards.");
            assert_eq!(s.st.player(P1).life, life1);
            assert_eq!(s.st.zones.hands[0].len(), hand0 - 1 + 2);
        }
    }
}

#[test]
fn what_stays_blocked() {
    let has = |c: &str, b: &str| {
        let got = forge_test_blockers(c);
        assert!(got.iter().any(|x| x == b), "{b} not in {got:?}");
    };
    // CR 101.4: several players each choosing.
    has(
        &FORK.replace(
            "Choices$ DBDraw,DBGain",
            "Defined$ Player | Choices$ DBDraw,DBGain",
        ),
        "GenericChoice:several choosers (CR 101.4)",
    );
    // An option with a target of its own (targets are chosen as it is put on the stack).
    has(
        &FORK.replace(
            "SVar:DBDraw:DB$ Draw | NumCards$ 1",
            "SVar:DBDraw:DB$ Draw | ValidTgts$ Player | NumCards$ 1",
        ),
        "GenericChoice:an option that targets, notes or sets X",
    );
    // CR 608.2d: an option that could be impossible.
    has(
        &FORK.replace(
            "SVar:DBDraw:DB$ Draw | NumCards$ 1",
            "SVar:DBDraw:DB$ Sacrifice | SacValid$ Creature",
        ),
        "GenericChoice:an option that can be impossible (CR 608.2d)",
    );
    // An option that may not be offered.
    has(
        &FORK.replace(
            "SVar:DBGain:DB$ GainLife | LifeAmount$ 3",
            "SVar:DBGain:DB$ GainLife | LifeAmount$ 3 | UnlessCost$ 2",
        ),
        "GenericChoice:an option that may not be offered (UnlessCost)",
    );
    // A random choice.
    has(
        &FORK.replace("ShowChoice$ True", "AtRandom$ True"),
        "param:GenericChoice.AtRandom",
    );
}
