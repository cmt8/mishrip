//! D-2326. CR 118.12a, 603.7, 608.2h. See docs/rules-notes/d2326-delayed-energy-sacrifice.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Spark Captain";
const ATTACK:&str="Name:Test Spark Captain
ManaCost:1 R
Types:Creature Pilot
PT:2/2
K:Haste
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Mirror | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Mirror:DB$ CopyPermanent | RememberTokens$ True | ValidTgts$ Creature.!token+YouCtrl+Other | TargetMin$ 0 | TargetMax$ 1 | TokenTapped$ True | TokenAttacking$ True | SubAbility$ Charge
SVar:Charge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SubAbility$ Wait
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Price | RememberObjects$ Remembered | SubAbility$ Clear | TriggerDescription$ Text.
SVar:Price:DB$ SacrificeAll | Defined$ DelayTriggerRememberedLKI | Controller$ You | UnlessCost$ PayEnergy<X> | UnlessPayer$ You
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:TriggerRemembered$CardManaCost
Oracle:Copy up to one other target nontoken creature you control as a tapped attacker. Get {E}{E}, then keep the copy at the next end step by paying its mana value in energy.";
const FOX: &str = "Name:Test Spark Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:2/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Spark Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Spark Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Spark Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Spark Fill\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spark Echo\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
fn attack(mana: &str, double: bool, players: u8) -> (Script, ObjectId, ObjectId) {
    let fox = FOX.replace("1 G", mana);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[ATTACK, &fox, CUT, TAKE, EXTRA, DOUBLE, PHASE], &[]),
        2326,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 8);
    }
    let source = sc.card(A, Battlefield, NAME);
    let model = sc.card(A, Battlefield, "Test Spark Fox");
    sc.card(B, Battlefield, "Test Spark Fox");
    sc.card(B, Hand, "Test Spark Borrow");
    sc.cards(
        A,
        Hand,
        &["Test Spark Fade", "Test Spark Mist", "Test Spark Fill"],
    );
    if double {
        sc.card(A, Battlefield, "Test Spark Echo");
    }
    let mut g = Script::new(sc.build());
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
    g.pick("captain attacks", |_, o| {
        matches!(o, OptionDesc::Attack {attacker, defender} if *attacker == source && *defender == B)
    });
    while g.kind() == ChoiceKind::DeclareAttackers {
        g.respond(Response::Pick(vec![]));
    }
    assert_eq!(g.options().len(), 1);
    (g, source, model)
}
fn end(g: &mut Script) {
    for _ in 0..60 {
        match g.kind() {
            ChoiceKind::Priority if g.st.turn.step == Step::End => {
                assert_eq!(g.st.stack.len(), 1);
                return;
            }
            ChoiceKind::Priority => g.pass(),
            ChoiceKind::DeclareBlockers => g.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    panic!("no end step");
}
fn tokens(g: &Script) -> Vec<ObjectId> {
    g.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| g.st.object(id).is_token)
        .collect()
}
fn decide(g: &mut Script, energy: u32, pay: bool) {
    assert_eq!((g.kind(), g.who()), (ChoiceKind::PayUnlessCost, A));
    if energy > 0 {
        assert!(g.has(|_, o| matches!(o, OptionDesc::PayCost{cost} if cost.energy==energy)));
    }
    g.pick("keep or sacrifice", |_, o| {
        matches!(o, OptionDesc::Decline) != pay
    })
    .pay();
}
#[test]
fn skip_the_target_for_energy_or_lose_the_whole_trigger_to_an_illegal_target() {
    for target in [false, true] {
        let (mut g, src, model) = attack("1 G", false, 2);
        let text = rules_text(g.st.card_def(src)).join(" ");
        assert!(
            text.contains("up to one")
                && text.contains("next end step")
                && text.contains("mana value"),
            "{text}"
        );
        if target {
            g.target_object(model)
                .cast("Test Spark Fade")
                .target_object(model)
                .pass_all();
        } else {
            g.respond(Response::Pick(vec![]));
        }
        g.pass_all();
        assert_eq!(
            g.st.player(A).counters_of(CounterKind::ENERGY),
            if target { 0 } else { 2 }
        );
        assert!(tokens(&g).is_empty());
        assert!(g.st.delayed.is_empty());
    }
}
#[test]
fn the_copy_can_attack_another_opponent_and_survives_source_removal() {
    let (mut g, src, model) = attack("1 G", false, 3);
    g.target_object(model).pass_all();
    assert!(matches!(g.kind(), ChoiceKind::ChooseDefender { .. }));
    g.pick(
        "other opponent",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==C),
    );
    let id = tokens(&g)[0];
    assert!(g.st.object(id).tapped);
    assert_eq!(chars(&g.st, id).name, "Test Spark Fox");
    assert_eq!(g.st.delayed[0].objects, [id]);
    g.cast("Test Spark Fade").target_object(src).pass_all();
    end(&mut g);
    assert_eq!((g.st.player(B).life, g.st.player(C).life), (40, 38));
    g.pass_all();
    decide(&mut g, 2, true);
    assert_eq!(tokens(&g), [id]);
    assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 0);
}
#[test]
fn payment_including_zero_is_optional_but_only_when_affordable() {
    for (mana, energy, pay) in [
        ("1 G", 2, false),
        ("X", 0, true),
        ("X", 0, false),
        ("2 G", 3, false),
    ] {
        let (mut g, _, model) = attack(mana, false, 2);
        g.target_object(model).pass_all();
        let id = tokens(&g)[0];
        end(&mut g);
        g.pass_all();
        if energy <= 2 {
            decide(&mut g, energy, pay);
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.objects.contains_key(&id), pay);
        assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 2);
    }
}
#[test]
fn one_price_includes_a_departed_member_before_or_after_the_delayed_trigger_fires() {
    for before in [true, false] {
        let (mut s, _, model) = attack("1 G", true, 2);
        s.target_object(model).pass_all();
        s.cast("Test Spark Fill").pass_all();
        let copies = tokens(&s);
        assert_eq!(copies.len(), 2);
        if !before {
            end(&mut s);
        }
        s.cast("Test Spark Fade")
            .target_object(copies[0])
            .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            if before {
                end(g);
            }
            g.pass_all();
            decide(g, 4, true);
            assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 0);
            assert_eq!(tokens(g), [copies[1]]);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn control_change_leaves_an_unpaid_copy_out_of_the_sacrifice() {
    let (mut g, _, model) = attack("1 G", true, 2);
    g.target_object(model).pass_all();
    let copies = tokens(&g);
    assert_eq!(copies.len(), 2);
    g.pass()
        .cast("Test Spark Borrow")
        .target_object(copies[0])
        .pass_all();
    end(&mut g);
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::Priority);
    assert_eq!(tokens(&g), [copies[0]]);
    assert_eq!(chars(&g.st, copies[0]).controller, B);
}
#[test]
fn unsupported_prices_and_target_changes_are_blocked() {
    for (from, to) in [
        ("PayEnergy<X>", "PayEnergy<Y>"),
        ("CardManaCost", "CardPower"),
        ("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        ("RememberTokens$ True", "RememberTokens$ False"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("End Of Turn", "Upkeep"),
    ] {
        assert!(
            !forge_test_blockers(&ATTACK.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn a_changed_model_sets_the_price_at_resolution() {
    let (mut g, source, model) = attack("2 G", false, 2);
    g.target_object(model).pass_all();
    let copy = tokens(&g)[0];
    end(&mut g);
    g.pick(
        "copy changes",
        |_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==copy),
    )
    .target_object(source)
    .pass_all();
    assert_eq!(chars(&g.st, copy).mana_value(), 2);
    g.pass_all();
    decide(&mut g, 2, true);
    assert_eq!(tokens(&g), [copy]);
}

#[test]
fn one_declined_price_sacrifices_the_whole_available_group() {
    for phase in [false, true] {
        let (mut g, _, model) = attack("G", true, 2);
        g.target_object(model).pass_all();
        let group = tokens(&g);
        assert_eq!(group.len(), 2);
        if phase {
            g.cast("Test Spark Mist").target_object(group[0]).pass_all();
        }
        end(&mut g);
        g.pass_all();
        decide(&mut g, 2, false);
        assert!(tokens(&g).is_empty());
        assert_eq!(g.st.player(A).counters_of(CounterKind::ENERGY), 2);
        if phase {
            assert_eq!(g.st.object(group[0]).zone, PhasedOut);
        }
    }
}
