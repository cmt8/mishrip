//! D-2413. CR 118.7, 601.2f–h, 701.21a, 800.4i.
use card_model::{SacrificeKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, mana::ManaType::Red, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BEAST: &str = "Test Ember Shade";
const DISCOUNT: &str = "Name:Test Ember Shade\nManaCost:1 R\nTypes:Creature Shade\nPT:3/3\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Total | EffectZone$ All\n\
 SVar:Total:PlayerCount$SacrificedThisTurn Permanent\nK:Haste\n\
 S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | ValidBlocker$ Creature.nonLegendary\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Smash | TriggerDescription$ Text.\n\
 SVar:Smash:DB$ Destroy | ValidTgts$ Artifact.OppCtrl,Creature.OppCtrl\nOracle:Text.";
const RUBY: &str = "Name:Test Ember Ruby\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const CLUE: &str = "Name:Test Ember Clue\nManaCost:0\nTypes:Artifact Clue\nA:AB$ LoseLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHATTER: &str = "Name:Test Ember Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COUNT: &str = "Name:Test Ember Count\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ Total | SpellDescription$ Text.\nSVar:Total:PlayerCount$SacrificedThisTurn Permanent\nOracle:Text.";
const OWN: &str = "Name:Test Ember Share\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ Total | SpellDescription$ Text.\nSVar:Total:PlayerCountPropertyYou$SacrificedThisTurn Permanent\nOracle:Text.";
const CREATE: &str = "Name:Test Ember Spark\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_spark | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_spark",
    "Name:Test Spark\nManaCost:no cost\nColors:colorless\nTypes:Artifact Food\nOracle:",
);
const ALL: &str = "Name:Test Ember End\nManaCost:0\nTypes:Instant\nA:SP$ SacrificeAll | ValidCards$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[DISCOUNT, RUBY, CLUE, SHATTER, COUNT, OWN, CREATE, ALL],
            &[TOKEN],
        ),
        2413,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Mountain", 10);
    }
    sc
}

#[test]
fn the_mana_ability_must_be_used_before_the_total_is_locked_to_get_the_reduction() {
    for early in [false, true] {
        let mut sc = scene();
        let land = sc.card(A, Battlefield, "Forest");
        sc.card(A, Battlefield, "Test Ember Ruby");
        let spell = sc.card(A, Hand, BEAST);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("permanents sacrificed this turn"), "{text}");
        if early {
            s.tap("Test Ember Ruby", Red).cast(BEAST);
        } else {
            s.cast(BEAST).tap("Test Ember Ruby", Red);
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        }
        s.pay().pass_all();
        assert_eq!(s.st.player(A).sacrifices_this_turn[&K::Permanent], 1);
        assert_eq!(s.st.object(land).tapped, !early);
        assert!(s.find(A, Battlefield, BEAST).is_some());
    }
}

#[test]
fn even_a_departed_players_sacrifice_counts_and_destruction_is_not_a_sacrifice() {
    let mut sc = scene();
    sc.life(B, 1);
    sc.card(A, Battlefield, "Mountain");
    sc.card(B, Battlefield, "Test Ember Clue");
    let victim = sc.card(C, Battlefield, "Test Ember Clue");
    sc.cards(
        A,
        Hand,
        &[
            BEAST,
            "Test Ember Fall",
            "Test Ember Share",
            "Test Ember Count",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Fall").target_object(victim).pass_all();
    assert!(!s.can_cast(BEAST));
    s.pass().activate("Test Ember Clue").pay().pass_all();
    assert!(s.st.player(B).has_lost);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Ember Share").pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.cast("Test Ember Count").pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.cast(BEAST).pay().pass_all();
    assert!(s.find(A, Battlefield, BEAST).is_some());
}

#[test]
fn all_players_and_tokens_count_once_but_never_pay_colored_mana() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Ember Clue");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Ember Spark",
            "Test Ember End",
            "Test Ember Share",
            "Test Ember Count",
            BEAST,
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Spark")
        .pass_all()
        .cast("Test Ember End")
        .pass_all()
        .keep_graveyard_order();
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).sacrifices_this_turn[&K::Permanent], 1);
    }
    assert!(!s.can_cast(BEAST));
    s.cast("Test Ember Share").pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.cast("Test Ember Count").pass_all();
    assert_eq!(s.st.player(A).life, 44);
    for _ in 0..80 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    for p in [A, B, C] {
        assert!(s.st.player(p).sacrifices_this_turn.is_empty());
    }
}

#[test]
fn unknown_scopes_and_unrecorded_filters_stay_blocked() {
    for key in [
        "PlayerCount$SacrificedThisTurn Creature",
        "PlayerCount$SacrificedThisTurn Permanent.YouCtrl",
        "PlayerCountSpell$SacrificedThisTurn Permanent",
    ] {
        let bad = DISCOUNT.replace("PlayerCount$SacrificedThisTurn Permanent", key);
        assert!(!forge_test_blockers(&bad).is_empty(), "{key}");
    }
}

#[test]
fn a_shared_filter_uses_only_the_recorded_kind() {
    for (kind, expected) in [
        ("Permanent.!token", 2),
        ("Artifact", 3),
        ("Food", 1),
        ("Clue", 2),
    ] {
        let count = COUNT.replace(
            "SacrificedThisTurn Permanent",
            &format!("SacrificedThisTurn {kind}"),
        );
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[CLUE, &count, ALL, CREATE], &[TOKEN]),
            2413,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [B, C] {
            sc.card(p, Battlefield, "Test Ember Clue");
        }
        sc.cards(
            A,
            Hand,
            &["Test Ember Spark", "Test Ember End", "Test Ember Count"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Ember Spark")
            .pass_all()
            .cast("Test Ember End")
            .pass_all()
            .keep_graveyard_order();
        s.cast("Test Ember Count").pass_all();
        assert_eq!(s.st.player(A).life, 40 + expected, "{kind}");
    }
}
