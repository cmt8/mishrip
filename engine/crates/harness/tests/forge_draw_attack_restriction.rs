//! D-1173. An optional group draw and a separate duration for each opponent.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, players::max_hand_size,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OFFER: &str = "Name:Test Spring Accord\nManaCost:3\nTypes:Creature Human\nPT:2/4\n\
 S:Mode$ Continuous | Affected$ Player | SetMaxHandSize$ Unlimited | Description$ Text.\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ask | TriggerDescription$ Text.\n\
 SVar:Ask:DB$ Draw | OptionalDecider$ True | Defined$ Player | RememberDrawn$ True | NumCards$ 1 | SubAbility$ Bind\n\
 SVar:Bind:DB$ Effect | EffectOwner$ RememberedOwner.Opponent | RememberObjects$ You | StaticAbilities$ Restriction | Duration$ UntilTheEndOfYourNextTurn | SubAbility$ Clear\n\
 SVar:Restriction:Mode$ CantAttack | ValidCard$ Creature.YouCtrl | Target$ Player.IsRemembered,Permanent.RememberedPlayerCtrl | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const EXTRA: &str = "Name:Test Spring Dawn\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const MOVE: &str = "Name:Test Spring Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Spring Scout\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Spring Clash\nManaCost:1\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Spring River\nManaCost:no cost\nColors:blue\nTypes:Creature Wizard\nPT:1/2\nOracle:";
const RUNNER: &str =
    "Name:Test Spring Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/3\nK:Haste\nOracle:Haste";
const GUIDE: &str = "Name:Test Spring Guide\nManaCost:2\nTypes:Creature Bird\nPT:2/2\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ 1 | Defined$ You\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OFFER, EXTRA, MOVE, WALKER, SIEGE, RUNNER, GUIDE], &[]),
        1173,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Spring Accord");
    sc
}
fn choose(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, p));
    let option = if yes {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("draw", |_, o| *o == option);
}
fn advance(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..50 {
        if s.st.turn.active == player && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            k => panic!("{k:?}"),
        };
    }
    panic!("didn't reach {step:?}");
}
#[test]
fn choices_before_draws_and_restriction_expires_after_the_accepting_opponents_extra_turn() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Spring Dawn", "Test Spring Wind"]);
    sc.card(B, Hand, "Test Spring Cat");
    let attacker_c = sc.card(C, Battlefield, "Test Spring Cat");
    let walker = sc.card(A, Battlefield, "Test Spring Scout");
    sc.counters(walker, K::LOYALTY, 4);
    let battle = sc.card(A, Battlefield, "Test Spring Clash");
    sc.counters(battle, K::DEFENSE, 3);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: C });
    let source = s.find(A, Battlefield, "Test Spring Accord").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("or permanents you control during their next turn"),
        "{text}"
    );
    assert_eq!(max_hand_size(&s.st, B), None);
    s.cast("Test Spring Dawn")
        .target_player(B)
        .pass_all()
        .pass_all()
        .pass_all();
    choose(&mut s, A, true);
    choose(&mut s, B, true);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        choose(t, C, false);
        assert_eq!(t.st.zones.hands[A.index()].len(), 2);
        assert_eq!(t.st.zones.hands[B.index()].len(), 2);
        assert_eq!(t.st.lasting.len(), 1);
        t.cast("Test Spring Wind").target_object(source).pass_all();
        advance(t, B, Step::PrecombatMain);
        t.cast("Test Spring Cat").pass_all();
        let attacker = t.find(B, Battlefield, "Test Spring Cat").unwrap();
        advance(t, B, Step::DeclareAttackers);
        let banned = [
            OptionDesc::Attack {
                attacker,
                defender: A,
            },
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            },
            OptionDesc::AttackBattle { attacker, battle },
        ];
        for o in &banned {
            assert!(!t.options().contains(o));
        }
        assert!(t.options().contains(&OptionDesc::Attack {
            attacker,
            defender: C
        }));
        t.respond(Response::Pick(vec![]));
        advance(t, B, Step::PrecombatMain);
        advance(t, B, Step::DeclareAttackers);
        assert!(t.st.lasting.is_empty());
        for o in &banned {
            assert!(t.options().contains(o));
        }
        advance(t, C, Step::DeclareAttackers);
        assert!(t.options().contains(&OptionDesc::Attack {
            attacker: attacker_c,
            defender: A
        }));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn accepting_the_offer_binds_the_opponent_even_if_the_draw_is_replaced() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Spring Guide");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    choose(&mut s, A, false);
    choose(&mut s, B, true);
    choose(&mut s, C, false);
    assert_eq!(s.st.zones.hands[C.index()].len(), 1);
    assert!(s.st.zones.hands[B.index()].is_empty());
    assert_eq!(s.st.lasting.len(), 1);
    assert_eq!(s.st.lasting[0].controller, B);
    assert_eq!(s.st.lasting[0].affected_player, Some(A));
}
#[test]
fn different_effects_do_not_share_a_restriction() {
    for bad in [
        OFFER.replace("OptionalDecider$ True", "OptionalDecider$ False"),
        OFFER.replace("RememberedOwner.Opponent", "RememberedOwner"),
        OFFER.replace("UntilTheEndOfYourNextTurn", "UntilYourNextTurn"),
        OFFER.replace(
            "Permanent.RememberedPlayerCtrl",
            "Planeswalker.RememberedPlayerCtrl",
        ),
        OFFER.replace("NumCards$ 1", "NumCards$ 2"),
        OFFER.replace("ClearRemembered", "ClearChosenCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
