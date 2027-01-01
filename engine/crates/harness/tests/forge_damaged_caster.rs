//! D-770. See docs/rules-notes/d770-damaged-caster.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::DamageTarget,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WISP: &str = "Name:Test Quiet Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\n\
A:AB$ Effect | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player.wasDealtCombatDamageThisTurnBySource | StaticAbilities$ Silence | RememberObjects$ Targeted | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
SVar:Silence:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player.IsRemembered\nOracle:Text.";
const GIFT: &str = "Name:Test Crisp Air\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Gain 1 life.";
const BIRD: &str =
    "Name:Test Quiet Kite\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Flash\nOracle:Flash";
fn scene(combat: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WISP, GIFT, BIRD], &[]),
        770,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Hand, &["Test Crisp Air", "Test Quiet Kite"]);
    }
    sc.turn(A, Step::PostcombatMain);
    let wisp = sc.card(A, Battlefield, "Test Quiet Wisp");
    let mut st = sc.build();
    let text = rules_text(st.card_def(wisp)).join(" ");
    assert!(
        text.contains("target player who was dealt combat damage")
            && text.contains("Until your next turn")
            && text.contains("noncreature spells"),
        "{text}"
    );
    for (p, combat) in [(C, false), (B, combat)] {
        execute(
            &mut st,
            GameAction::Damage {
                source: wisp,
                target: DamageTarget::Player(p),
                amount: 1,
                combat,
                deathtouch: false,
                infect: false,
                wither: false,
            },
        );
    }
    Script::new(st)
}
fn until(s: &mut Script, p: PlayerId) {
    for _ in 0..150 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("unreached upkeep");
}
#[test]
fn caster_and_affected_player_are_distinct_across_turns() {
    let mut s = scene(true);
    s.activate("Test Quiet Wisp");
    assert_eq!(s.options().len(), 1);
    s.target_player(B);
    assert!(s.find(A, Graveyard, "Test Quiet Wisp").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let view = player_view(&g.st, C);
        assert_eq!(view.lasting[0].affected_player, Some(B));
        assert!(view.lasting[0].until_your_turn_begins);
        assert!(g.can_cast("Test Crisp Air"));
        g.pass();
        assert!(g.can_cast("Test Quiet Kite") && !g.can_cast("Test Crisp Air"));
        g.pass();
        assert!(g.can_cast("Test Crisp Air"));
        until(g, B);
        assert!(!g.can_cast("Test Crisp Air"));
        until(g, A);
        assert!(player_view(&g.st, C).lasting.is_empty());
        g.pass();
        assert!(g.can_cast("Test Crisp Air"));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn noncombat_damage_alone_gives_no_legal_target() {
    let s = scene(false);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn refuse_unrelated_casters_filters_and_durations() {
    for t in [
        WISP.replace("Caster$ Player.IsRemembered", "Caster$ Opponent"),
        WISP.replace("Card.nonCreature", "Card"),
        WISP.replace("UntilYourNextTurn", "Permanent"),
        WISP.replace("Targeted", "Self"),
    ] {
        assert!(!forge_test_blockers(&t).is_empty(), "{t}");
    }
}
