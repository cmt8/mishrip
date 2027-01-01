//! D-812. See docs/rules-notes/d812-set-life.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DOUBLE: &str = "Name:Test Echo River\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetLife | ValidTgts$ Player | LifeAmount$ NewLife | SubAbility$ Away | SpellDescription$ Text.\n\
 SVar:NewLife:TargetedPlayer$LifeTotal/Twice\n\
 SVar:Away:DB$ ChangeZone | Origin$ Stack | Destination$ Library | Shuffle$ True | Defined$ Parent\nOracle:Text.";
const FIXED: &str = "Name:Test Bell River\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetLife | ValidTgts$ Player | LifeAmount$ 13 | SpellDescription$ Text.\nOracle:Text.";
const START: &str = "Name:Test Spring Brook\nManaCost:0\nTypes:Creature Fish\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Spring | TriggerDescription$ Text.\n\
 SVar:Spring:DB$ SetLife | Defined$ You | LifeAmount$ Goal\nSVar:Goal:Count$YourStartingLife/HalfUp\nOracle:Text.";
const LOW: &str = "Name:Test Quiet Basin\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ SetLife | Defined$ Player | LifeAmount$ Bound | SpellDescription$ Text.\n\
 SVar:Bound:PlayerCountPlayers$LowestLifeTotal\nOracle:Text.";
const EACH: &str = "Name:Test Perch Count\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Count | SpellDescription$ Text.\n\
 SVar:Count:DB$ SetLife | Defined$ Player.IsRemembered | LifeAmount$ Total\n\
 SVar:Total:Count$Valid Creature.RememberedPlayerCtrl\nOracle:Text.";
const SAFE: &str = "Name:Test Deep Anchor\nManaCost:3\nTypes:Artifact\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Dry Basin\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const DOUBLE_GAIN: &str = "Name:Test Spring Pool\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const DOUBLE_LOSS: &str = "Name:Test Fall Pool\nManaCost:2\nTypes:Artifact\n\
 R:Event$ LifeReduced | ActiveZones$ Battlefield | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Pay | Description$ Text.\n\
 SVar:Pay:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
const LANTERN: &str = "Name:Test Pond Lantern\nManaCost:1\nTypes:Artifact\n\
 A:AB$ SetLife | Cost$ T | Defined$ You | LifeAmount$ Goal | SpellDescription$ Text.\nSVar:Goal:Count$CardCounters.CHARGE\nOracle:Text.";
fn scene() -> Scenario {
    let shield = "Name:Test Riverbank\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
    let destroy = "Name:Test Pond Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    let high = LOW
        .replace("Quiet Basin", "High Basin")
        .replace("Lowest", "Highest");
    let mut cfg = GameConfig::commander(3);
    cfg.starting_life = 35;
    let mut sc = Scenario::new(
        cfg,
        forge_test_catalog(
            &[
                DOUBLE,
                FIXED,
                START,
                LOW,
                &high,
                EACH,
                SAFE,
                LOCK,
                DOUBLE_GAIN,
                DOUBLE_LOSS,
                LANTERN,
                shield,
                destroy,
            ],
            &[],
        ),
        812,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Echo River",
            "Test Bell River",
            "Test Spring Brook",
            "Test Quiet Basin",
            "Test High Basin",
            "Test Perch Count",
            "Test Pond Break",
        ],
    );
    sc
}
#[test]
fn cr_119_5_gain_or_lose_only_the_difference_or_do_nothing() {
    for start in [9, 13, 20] {
        let mut sc = scene();
        sc.life(B, start);
        let mut s = Script::new(sc.build());
        s.cast("Test Bell River").target_player(B).pay().pass_all();
        let b = s.st.player(B);
        assert_eq!(b.life, 13);
        assert_eq!(b.life_lost_this_turn, (start - 13).max(0) as u32);
        assert_eq!(b.life_gained_this_turn, (13 - start).max(0) as u32);
        assert_eq!(
            s.count(|e| matches!(e, Event::LifeChanged { player: B, .. })),
            usize::from(start != 13)
        );
        assert_eq!(b.damage_received_this_turn, 0);
    }
}
#[test]
fn cr_701_10d_signed_doubling_includes_zero_and_the_spell_shuffles_only_on_resolution() {
    for start in [-4, 0, 9] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Deep Anchor");
        sc.life(B, start);
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Echo River").unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("Double target player's life total"), "{text}");
        s.cast("Test Echo River").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, start * 2);
        assert!(s.find(A, Library, "Test Echo River").is_some());
    }
    let mut sc = scene();
    sc.card(B, Hand, "Test Riverbank");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo River")
        .target_player(B)
        .pass()
        .cast("Test Riverbank")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Echo River").is_some());
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn replacement_order_before_changing_the_total_and_prohibition_in_either_direction() {
    let mut sc = scene();
    sc.life(B, 11);
    sc.cards(B, Battlefield, &["Test Spring Pool", "Test Spring Pool"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Bell River").target_player(B).pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
    assert_eq!(s.st.player(B).life, 11);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.player(B).life, 19);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    for start in [4, 18] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Dry Basin");
        sc.life(B, start);
        let mut s = Script::new(sc.build());
        s.cast("Test Bell River").target_player(B).pass_all();
        assert_eq!(s.st.player(B).life, start);
        assert_eq!(
            s.count(|e| matches!(e, Event::LifeChanged { player: B, .. })),
            0
        );
    }
}
#[test]
fn replaced_loss_does_not_change_the_shared_signed_minimum_for_later_players() {
    let mut sc = scene();
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Test Deep Anchor");
    }
    sc.card(A, Battlefield, "Test Fall Pool");
    sc.life(A, -3);
    sc.life(B, 5);
    sc.life(C, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Quiet Basin").pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [-3, -11, -7]);
    s.cast("Test High Basin").pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [-3, -3, -3]);
}
#[test]
fn half_starting_life_rounds_up_and_each_player_counts_their_own_creatures() {
    let mut sc = scene();
    sc.life(A, 9);
    sc.cards(B, Battlefield, &["Test Spring Brook", "Test Spring Brook"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Brook").pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 18);
    s.cast("Test Perch Count").pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [1, 2, 0]);
    assert!(!s.st.in_game(C));
}
#[test]
fn last_known_counter_count_of_the_activated_source() {
    let mut sc = scene();
    let lantern = sc.card(A, Battlefield, "Test Pond Lantern");
    sc.counters(lantern, CounterKind::CHARGE, 5);
    let mut s = Script::new(sc.build());
    s.activate("Test Pond Lantern").pay();
    s.cast("Test Pond Break")
        .target_object(lantern)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 5);
}
#[test]
fn refuse_other_subjects_omitted_amounts_and_unsigned_calculations_on_signed_totals() {
    for bad in [
        DOUBLE.replace("TargetedPlayer$LifeTotal", "Count$YourLifeTotal"),
        DOUBLE.replace("Twice", "Plus.1"),
        DOUBLE.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        FIXED.replace("LifeAmount$ 13 | ", ""),
        FIXED.replace("LifeAmount$ 13", "LifeAmount$ 13 | Redistribute$ True"),
        START.replace("YourStartingLife", "YourLifeTotal"),
        LOW.replace("PlayerCountPlayers", "PlayerCountOpponents"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn optional_toughness_and_intervening_life_checks_use_the_state_at_resolution() {
    let optional = START
        .replace("Execute$ Spring", "Execute$ Spring | OptionalDecider$ You")
        .replace(
            "Count$YourStartingLife/HalfUp",
            "Count$Valid Creature.YouCtrl$CardToughness",
        );
    let conditional = START
        .replace(
            "Execute$ Spring",
            "Execute$ Spring | CheckSVar$ Now | SVarCompare$ LTGoal",
        )
        .replace(
            "Count$YourStartingLife/HalfUp",
            "Count$YourStartingLife\nSVar:Now:Count$YourLifeTotal",
        );
    let mut cfg = GameConfig::commander(2);
    cfg.starting_life = 35;
    for (card, start, respond, expected) in [
        (&optional, 21, false, 4),
        (&conditional, 21, false, 35),
        (&conditional, 35, false, 35),
        (&conditional, 21, true, 42),
    ] {
        let mut sc = Scenario::new(cfg.clone(), forge_test_catalog(&[card, DOUBLE], &[]), 812);
        sc.card(A, Battlefield, "Test Spring Brook");
        sc.cards(A, Hand, &["Test Echo River", "Test Spring Brook"]);
        sc.life(A, start);
        let mut s = Script::new(sc.build());
        s.cast("Test Spring Brook").pass_all();
        assert_eq!(s.st.stack.len(), usize::from(start < 35));
        if respond {
            s.cast("Test Echo River").target_player(A).pass_all();
        }
        if start < 35 {
            s.pass_all();
        }
        if card == &optional {
            let id = s.find(A, Battlefield, "Test Spring Brook").unwrap();
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("you may have your life total become"),
                "{text}"
            );
            s.pick("accept", |_, o| *o == engine_core::OptionDesc::Accept);
        }
        assert_eq!(s.st.player(A).life, expected);
    }
}
