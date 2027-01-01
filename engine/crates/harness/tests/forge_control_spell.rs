//! D-871. CR 112.2, 115.7d, 608.3, 705.2 and 800.4a. Invented cards.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::LossReason,
    layers::controller_of,
    player_view, step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TAKE: &str = "Name:Test Takeover\nManaCost:0\nTypes:Instant\n\
    A:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Redirect\n\
    SVar:Redirect:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const PRICE: &str = "Name:Test Intervene\nManaCost:4 U\nTypes:Instant\n\
    S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ ExileFromHand<2/Card.Blue+Other>\n\
    A:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card.nonCreature | SubAbility$ Aim\n\
    SVar:Aim:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const FLIP: &str = "Name:Test Risky Venture\nManaCost:0\nTypes:Instant\n\
    A:SP$ FlipCoin | TargetType$ Spell | TgtZone$ Stack | ValidTgts$ Card | WinSubAbility$ Take | LoseSubAbility$ Deny\n\
    SVar:Take:DB$ ControlSpell | Mode$ Gain | Defined$ Targeted | SubAbility$ Aim\n\
    SVar:Aim:DB$ ChangeTargets | Defined$ Targeted | Optional$ True\n\
    SVar:Deny:DB$ Counter | Defined$ Targeted\nOracle:Text.";
const FIRE: &str = "Name:Test Wild Spark\nManaCost:X R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Opponent | NumDmg$ X | SubAbility$ Draw\n\
    SVar:Draw:DB$ Draw\nSVar:X:Count$xPaid\nOracle:Text.";
const BANNER: &str = "Name:Test Banner\nManaCost:0\nTypes:Artifact\nOracle:";
const WISP: &str = "Name:Test Blue Wisp\nManaCost:U\nTypes:Creature Spirit\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell\nOracle:Text.";

fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TAKE, PRICE, FLIP, FIRE, BANNER, WISP, STOP], &[]),
        871,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Battlefield,
        &["Mountain", "Mountain", "Mountain", "Island"],
    );
    sc
}

fn pay_pair(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0, 1]));
}

#[test]
fn gain_precedes_new_target_and_keeps_x_caster_and_choice_on_reload() {
    let mut sc = scenario();
    sc.card(A, Hand, "Test Wild Spark");
    sc.cards(
        B,
        Hand,
        &["Test Intervene", "Test Blue Wisp", "Test Blue Wisp"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Wild Spark").x(2).target_player(B).pay().pass();
    let spell = s.find(A, Stack, "Test Wild Spark").unwrap();
    s.cast_with("Test Intervene").target_object(spell);
    pay_pair(&mut s);
    s.pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.kind(),
        ChoiceKind::NewTarget {
            object: spell,
            slot: 0
        }
    );
    assert_eq!(s.st.object(spell).arrived.cast.unwrap().by, A);
    assert_eq!(s.st.stack_object(spell).unwrap().x, 2);
    assert_eq!(controller_of(&s.st, spell), B);
    assert_eq!(s.st.stack_object(spell).unwrap().controller, B);
    assert!(
        player_view(&s.st, C)
            .stack
            .iter()
            .any(|so| so.id == spell && so.controller == B)
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::ControlChanged{object,controller:B} if *object==spell)),
        1
    );
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![999])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut other] {
        g.target_player(A).pass_all();
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.zones.list(Hand, B).len(), 1);
        assert!(g.st.zones.list(Hand, A).is_empty());
        assert!(g.find(A, Graveyard, "Test Wild Spark").is_some());
        assert_eq!(g.st.zones.exile.len(), 2);
    }
    assert_eq!(s.st.state_hash(), other.st.state_hash());
    assert_eq!(&s.events[mark..], other.events);
}

#[test]
fn may_keep_the_old_target_even_if_illegal_for_the_new_controller() {
    let mut sc = scenario();
    sc.card(A, Hand, "Test Wild Spark");
    sc.card(B, Hand, "Test Takeover");
    let mut s = Script::new(sc.build());
    s.cast("Test Wild Spark")
        .x(1)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Takeover")
        .target("Test Wild Spark")
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.st.zones.list(Hand, B).is_empty());
}

#[test]
fn spell_target_restriction_and_an_untargeted_permanent() {
    for body in ["Test Blue Wisp", "Test Banner"] {
        let mut sc = scenario();
        sc.card(A, Hand, body);
        sc.cards(
            B,
            Hand,
            &[
                "Test Intervene",
                "Test Blue Wisp",
                "Test Blue Wisp",
                "Test Takeover",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast(body).pay().pass();
        assert_eq!(s.can_cast_with("Test Intervene"), body == "Test Banner");
        s.cast("Test Takeover").target(body).pass_all().pass_all();
        let id = s.find(A, Battlefield, body).unwrap();
        assert_eq!(controller_of(&s.st, id), B);
        assert_eq!(s.st.object(id).arrived.cast.unwrap().by, A);
    }
}

#[test]
fn both_coin_outcomes_use_the_already_targeted_spell() {
    for pick in [0, 1] {
        let mut sc = scenario();
        sc.card(A, Hand, "Test Banner");
        sc.card(B, Hand, "Test Risky Venture");
        let mut s = Script::new(sc.build());
        s.cast("Test Banner")
            .pass()
            .cast("Test Risky Venture")
            .target("Test Banner")
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::CallCoin);
        assert_eq!(s.options(), [OptionDesc::Heads, OptionDesc::Tails]);
        assert_eq!(s.who(), B);
        s.respond(Response::Pick(vec![pick]));
        let heads = s
            .events
            .iter()
            .find_map(|e| match e {
                Event::CoinFlipped { heads, .. } => Some(*heads),
                _ => None,
            })
            .unwrap();
        if heads == (pick == 0) {
            assert_eq!(s.st.stack[0].controller, B);
            s.pass_all();
            let id = s.find(A, Battlefield, "Test Banner").unwrap();
            assert_eq!(controller_of(&s.st, id), B);
        } else {
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Graveyard, "Test Banner").is_some());
        }
    }
}

#[test]
fn target_gone_before_resolution_means_no_flip() {
    let mut sc = scenario();
    sc.card(A, Hand, "Test Banner");
    sc.card(B, Hand, "Test Risky Venture");
    sc.card(C, Hand, "Test Stop");
    let mut s = Script::new(sc.build());
    s.cast("Test Banner")
        .pass()
        .cast("Test Risky Venture")
        .target("Test Banner")
        .pass()
        .cast("Test Stop")
        .target("Test Banner")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 0);
}

#[test]
fn departing_players_end_their_control_effects_including_intermediate_ones() {
    for (first, second, remaining) in [(C, B, B), (B, C, C)] {
        let mut sc = scenario();
        sc.card(A, Hand, "Test Banner");
        sc.card(B, Hand, "Test Takeover");
        sc.card(C, Hand, "Test Takeover");
        let mut s = Script::new(sc.build());
        s.cast("Test Banner")
            .pass()
            .cast("Test Takeover")
            .target("Test Banner")
            .pass_all()
            .pass()
            .pass()
            .cast("Test Takeover")
            .target("Test Banner")
            .pass_all();
        let id = s.find(A, Stack, "Test Banner").unwrap();
        assert_eq!(controller_of(&s.st, id), C);
        for (p, expected) in [(first, remaining), (second, A)] {
            execute(
                &mut s.st,
                GameAction::LoseGame {
                    player: p,
                    reason: LossReason::ZeroLife,
                },
            );
            execute(&mut s.st, GameAction::LeaveGame { player: p });
            assert_eq!(s.st.stack_object(id).unwrap().controller, expected);
            assert_eq!(controller_of(&s.st, id), expected);
        }
    }
}

#[test]
fn describes_control_and_blocks_unsupported_exchanges_or_redirects() {
    for script in [TAKE, PRICE, FLIP] {
        let cat = forge_test_catalog(&[script], &[]);
        let name = script
            .lines()
            .next()
            .unwrap()
            .strip_prefix("Name:")
            .unwrap();
        let text = card_model::describe::rules_text(cat.get(cat.find(name).unwrap()))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("gain control") && text.contains("choose new targets"),
            "{text}"
        );
        if script == PRICE {
            assert!(text.contains("target noncreature spell"), "{text}");
        }
        if script == FLIP {
            assert!(
                text.contains("choose target spell") && text.contains("counter that spell"),
                "{text}"
            );
        }
    }
    for invalid in [
        TAKE.replace("Mode$ Gain", "Mode$ Exchange"),
        TAKE.replace("TargetType$ Spell", "TargetType$ Spell,Activated"),
        TAKE.replace("Optional$ True", "Optional$ False"),
        PRICE.replace("Defined$ Targeted", "Defined$ Self"),
        FLIP.replace("DB$ Counter", "DB$ Draw"),
        FLIP.replace("TgtZone$ Stack", "TgtZone$ Hand"),
        FLIP.replace("Mode$ Gain", "Mode$ Gain | NewController$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn a_copy_starts_under_independent_control() {
    let mut sc = scenario();
    sc.card(A, Hand, "Test Banner");
    sc.card(B, Hand, "Test Takeover");
    let mut s = Script::new(sc.build());
    s.cast("Test Banner")
        .pass()
        .cast("Test Takeover")
        .target("Test Banner")
        .pass_all();
    let original = s.find(A, Stack, "Test Banner").unwrap();
    let written_on = s.st.object(original).card;
    execute(
        &mut s.st,
        GameAction::CopyStackObject {
            original,
            controller: C,
            except: vec![],
            written_on,
        },
    );
    let copy = s.st.stack.last().unwrap();
    assert_eq!(copy.controller, C);
    assert!(copy.previous_controllers.is_empty());
    assert_eq!(
        s.st.stack_object(original).unwrap().previous_controllers,
        [A]
    );
}

#[test]
fn alternative_price_cannot_exile_the_spell_itself() {
    let mut sc = scenario();
    sc.card(A, Hand, "Test Banner");
    sc.cards(B, Hand, &["Test Intervene", "Test Blue Wisp"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Banner").pass();
    assert!(!s.can_cast_with("Test Intervene"));
}
