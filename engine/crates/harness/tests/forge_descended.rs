//! D-829. CR 700.11, 603.4. A permanent card put in your graveyard this turn.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Quarry\nManaCost:0\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You.descended | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\n\
SVar:More:DB$ GainLife | LifeAmount$ 2\nOracle:At the beginning of your end step, if you descended this turn, you gain 2 life.";
const MILL: &str = "Name:Test Dig Stone\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | SpellDescription$ Text.\nOracle:Mill a card.";
const EXILE: &str = "Name:Test Remove Stone\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target land card from a graveyard.";
const ASH: &str = "Name:Test Burning Quarry\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const TOKEN: &str = "Name:Test Cold Clay\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_statue | SpellDescription$ Text.\nOracle:Create a 1/1 colorless Golem artifact creature token.";
const STATUE: &str =
    "Name:Test Clay Statue\nManaCost:no cost\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:";
const BREAK: &str = "Name:Test Break Statue\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const CORE: &str = "Name:Test Tin Quarry\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Toss | TriggerDescription$ Text.\n\
SVar:Toss:DB$ Discard | AnyNumber$ True | Optional$ True | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ More\n\
SVar:More:DB$ Draw | Defined$ You | NumCards$ Remembered$Amount/Plus.1 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You.descended | TriggerZones$ Battlefield | Execute$ Place | TriggerDescription$ Text.\n\
SVar:Place:DB$ PutCounter | CounterType$ CHARGE | SubAbility$ Check\n\
SVar:Check:DB$ Branch | BranchConditionSVar$ Count$CardCounters.CHARGE | BranchConditionSVarCompare$ GE3 | TrueSubAbility$ Empty\n\
SVar:Empty:DB$ RemoveCounter | CounterType$ CHARGE | CounterNum$ All | SubAbility$ Flip\n\
SVar:Flip:DB$ SetState | Defined$ Self | Mode$ Transform\nAlternateMode:DoubleFaced\n\
Oracle:When this artifact enters, discard any number of cards, then draw that many cards plus one.\\nAt the beginning of your end step, if you descended this turn, put a charge counter on this artifact. Then if there are three or more charge counters on it, remove those counters and transform it.\n\nALTERNATE\n\n\
Name:Test Shining Hill\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\n\
T:Mode$ SpellCast | ValidCard$ Permanent | ValidSA$ Spell.ManaFromCard.StrictlySelf | ValidActivatingPlayer$ You | Execute$ Find | TriggerDescription$ Text.\n\
SVar:Find:DB$ Discover | Num$ TriggeredSpellAbility$CardManaCostLKI\n\
Oracle:{T}: Add {G}.\\nWhenever you cast a permanent spell using mana produced by this land, discover X, where X is that spell's mana value.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, MILL, EXILE, ASH, TOKEN, BREAK, CORE, MAKER],
            &[("test_statue", STATUE)],
        ),
        829,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn descent_precedes_the_watcher_persists_after_exile_and_resets() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Dig Stone", "Test Remove Stone", "Test Quarry"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Dig Stone")
        .pay()
        .pass_all()
        .cast("Test Remove Stone")
        .target("Forest")
        .pay()
        .pass_all()
        .cast("Test Quarry")
        .pay()
        .pass_all();
    assert!(player_view(&s.st, B).players[0].descended_this_turn);
    assert!(!s.st.player(B).descended_this_turn);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let idx = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert!(!g.st.player(A).descended_this_turn);
    }
    assert_eq!(&s.events[idx..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_token_an_instant_or_a_card_exiled_instead_never_counts() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Quarry");
    sc.cards(A, Hand, &["Test Cold Clay", "Test Break Statue"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cold Clay")
        .pay()
        .pass_all()
        .cast("Test Break Statue")
        .target("Test Clay Statue")
        .pay()
        .pass_all()
        .pass_all();
    assert!(!s.st.player(A).descended_this_turn);
    assert!(s.st.stack.is_empty());
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Quarry");
    sc.card(B, Battlefield, "Test Burning Quarry");
    sc.card(A, Hand, "Test Dig Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Dig Stone").pay().pass_all().pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(!s.st.player(A).descended_this_turn);
    assert!(s.st.stack.is_empty());
}
#[test]
fn draw_one_more_than_the_actual_discards_even_at_zero() {
    for n in 0..=2 {
        let mut sc = scene();
        sc.cards(A, Hand, &["Test Tin Quarry", "Island", "Mountain"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Tin Quarry").pay().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Discard);
        s.respond(Response::Pick((0..n).collect()))
            .keep_graveyard_order();
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            n + 1
        );
        assert_eq!(s.st.player(A).descended_this_turn, n > 0);
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(n > 0));
    }
}
#[test]
fn count_after_placing_the_new_counter_before_removing_and_transforming() {
    for prior in [1, 2] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Tin Quarry");
        sc.counters(id, CounterKind::CHARGE, prior);
        sc.card(A, Hand, "Test Dig Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Dig Stone")
            .pay()
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(
            chars(&s.st, id).name,
            if prior == 1 {
                "Test Tin Quarry"
            } else {
                "Test Shining Hill"
            }
        );
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::CHARGE),
            if prior == 1 { 2 } else { 0 }
        );
    }
}
#[test]
fn reject_other_players_phases_and_unbound_counts() {
    for bad in [
        WATCH.replace("You.descended", "Opponent.descended"),
        WATCH.replace("End of Turn", "Upkeep"),
        CORE.replace("Remembered$Amount/Plus.1", "Remembered$Amount/Plus.5"),
        CORE.replace("CardCounters.CHARGE", "CardCounters.CHARGE/Times.2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1853. A count at resolution can see descents before the source
// arrived and after the end step began.
const MAKER: &str = "Name:Test Clay Architect\nManaCost:0\nTypes:Creature Construct Golem\nPT:*/*\n\
S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ Y | SetToughness$ Y | Description$ Text.\n\
SVar:Y:Count$Valid Creature.Golem+YouCtrl,Creature.Construct+YouCtrl\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenAmount$ N | TokenScript$ test_statue\n\
SVar:N:Count$YouDescendedThisTurn\nOracle:Text.";

#[test]
fn cr_700_11_each_arrival_after_a_land_counts_even_during_the_end_step() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &[
            "Test Dig Stone",
            "Test Dig Stone",
            "Test Dig Stone",
            "Test Remove Stone",
            "Test Clay Architect",
        ],
    );
    sc.cards(A, Library, &["Island", "Test Quarry", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dig Stone")
        .pay()
        .pass_all()
        .cast("Test Remove Stone")
        .target("Forest")
        .pay()
        .pass_all()
        .cast("Test Clay Architect")
        .pay()
        .pass_all()
        .cast("Test Dig Stone")
        .pay()
        .pass_all();
    let id = s.find(A, Battlefield, "Test Clay Architect").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("the number of times you descended this turn"),
        "{text}"
    );
    assert_eq!(chars(&s.st, id).power, Some(1));
    assert_eq!(s.st.player(A).descents_this_turn(), 2);
    assert_eq!(
        player_view(&s.st, B).players[0].additional_descents_this_turn,
        1
    );
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Dig Stone").pay().pass_all().pass_all();
        assert_eq!(g.st.player(A).descents_this_turn(), 3);
        assert_eq!(g.st.player(B).descents_this_turn(), 0);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).is_token)
                .count(),
            3
        );
        assert_eq!(chars(&g.st, id).power, Some(4));
        g.pass_all();
        assert_eq!(g.st.player(A).descents_this_turn(), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn replacement_leaves_zero_descents_and_an_unconditional_trigger() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Burning Quarry");
    sc.card(A, Battlefield, "Test Clay Architect");
    sc.card(A, Hand, "Test Dig Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Dig Stone").pay().pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).descents_this_turn(), 0);
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).is_token)
    );
}

#[test]
fn only_the_supported_player_and_turn_history_are_accepted() {
    for wrong in [
        "OpponentDescendedThisTurn",
        "YouDescendedLastTurn",
        "YouDescendedThisTurn+1",
    ] {
        let bad = WATCH.replace("LifeAmount$ 2", "LifeAmount$ N").replace(
            "Oracle:",
            &"SVar:N:Count$WRONG\nOracle:".replace("WRONG", wrong),
        );
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_2b_conditional_mode_count_reads_descent_on_announcement() {
    const FORK: &str = "Name:Test Quarry Fork\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Charm | MinCharmNum$ 1 | CharmNum$ Count$Compare Y GE1.2.1 | Choices$ Study,Recover | AdditionalDescription$ If you descended this turn, you may choose both instead.\n\
SVar:Study:DB$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
SVar:Recover:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.\n\
SVar:Y:Count$YouDescendedThisTurn\nOracle:Choose one. If you descended this turn, you may choose both instead.\\n• Draw a card.\\n• You gain 3 life.";
    for mill in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[FORK, MILL], &[]),
            1853,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        sc.cards(A, Hand, &["Test Dig Stone", "Test Quarry Fork"]);
        let mut s = Script::new(sc.build());
        if mill {
            s.cast("Test Dig Stone").pay().pass_all();
        }
        let count = 1 + usize::from(mill);
        s.cast("Test Quarry Fork");
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickN { min: 1, max: count }
        );
        s.respond(Response::Pick((0..count).collect()))
            .pay()
            .pass_all();
        assert_eq!(s.st.player(A).life, if mill { 43 } else { 40 });
    }
}
