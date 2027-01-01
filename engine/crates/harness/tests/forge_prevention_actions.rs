//! D-269. See docs/rules-notes/d269-prevention-actions.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{Event, GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MILL: &str = "Name:Test Silent Field\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | PreventionEffect$ True | AlwaysReplace$ True | ValidTarget$ You | ReplaceWith$ Drown | Description$ Text.\n\
    SVar:Drown:DB$ Mill | Defined$ ReplacedTarget | NumCards$ N\nSVar:N:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
const STONE: &str = "Name:Test Deep Stone\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BEACON: &str = "Name:Test Deep Beacon\nManaCost:0\nTypes:Artifact\n\
    A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Frost Blot\nManaCost:0\nTypes:Instant\n\
    A:SP$ Effect | ReplacementEffects$ Freeze | SpellDescription$ Text.\n\
    SVar:Freeze:Event$ DamageDone | ActiveZones$ Command | ValidTarget$ You | PreventionEffect$ True | ReplaceWith$ Make | Description$ Text.\n\
    SVar:Make:DB$ Token | TokenAmount$ N | TokenScript$ test_bat\nSVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
const BAT: [(&str, &str); 1] = [(
    "test_bat",
    "Name:Test Snow Bat\nManaCost:no cost\nTypes:Creature Bat\nColors:blue\nPT:2/1\nK:Flying\nOracle:Flying",
)];
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![STONE, BEACON];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &BAT),
        269,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn prevented(s: &Script) -> u32 {
    s.events
        .iter()
        .map(|e| match e {
            Event::DamagePrevented { amount, .. } => *amount,
            _ => 0,
        })
        .sum()
}

#[test]
fn mill_only_the_recipient_twice_or_mill_every_opponent_once() {
    let opponents=MILL.replace("ValidTarget$ You","ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Opponent | ExecuteMode$ PerSource")
        .replace("ReplacedTarget","Opponent").replace("/Twice","");
    for (effect, owner, first, other) in [(MILL, B, 6, 0), (&opponents, A, 3, 3)] {
        let mut sc = scene(&[effect]);
        sc.card(owner, Battlefield, "Test Silent Field");
        sc.card(A, Hand, "Test Deep Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Deep Stone").target_player(B).pay().pass_all();
        for (p, n) in [(A, 0), (B, first), (C, other)] {
            assert_eq!(s.st.zones.list(Library, p).len(), 10 - n);
            assert_eq!(s.st.player(p).life, 40);
        }
        assert_eq!(prevented(&s), 3);
    }
}

#[test]
fn additional_draws_belong_to_the_controller_of_the_departed_source() {
    let veil = "Name:Test Deep Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | PreventionEffect$ True | ExecuteMode$ PerSource | ReplaceWith$ Know | Description$ Text.\n\
        SVar:Know:DB$ Draw | Defined$ ReplacedSourceController | NumCards$ N\nSVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    let mut sc = scene(&[veil]);
    let owl = sc.card(B, Battlefield, "Test Deep Owl");
    sc.card(A, Battlefield, "Test Deep Beacon");
    let mut s = Script::new(sc.build());
    s.activate("Test Deep Beacon")
        .target_object(owl)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 3);
    assert!(s.st.zones.list(Hand, B).is_empty());
    assert_eq!(s.st.object(owl).damage_marked, 0);
    assert_eq!(prevented(&s), 3);
}

#[test]
fn one_life_gain_for_simultaneous_damage_to_different_recipients() {
    let field = "Name:Test Wide Snow\nManaCost:0\nTypes:Instant\n\
        A:SP$ Effect | ReplacementEffects$ Snow | SpellDescription$ Text.\n\
        SVar:Snow:Event$ DamageDone | ValidSource$ Spell | PreventionEffect$ True | ReplaceWith$ Gain | Description$ Text.\n\
        SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ N\nSVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    let wave = "Name:Test Deep Wave\nManaCost:0\nTypes:Instant\n\
        A:SP$ DamageAll | ValidPlayers$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[field, wave]);
    sc.cards(A, Hand, &["Test Wide Snow", "Test Deep Wave"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wide Snow").pay().pass_all();
    s.cast("Test Deep Wave").pay().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 40);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::LifeChanged {
            player: A,
            delta: 6,
            ..
        }
    )));
    assert_eq!(prevented(&s), 6);
}

#[test]
fn the_tokens_use_normal_creation_replacements() {
    let cloud = "Name:Test Ice Cloud\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Double | Description$ Text.\n\
        SVar:Double:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
    let mut sc = scene(&[TOKEN, cloud]);
    sc.card(A, Battlefield, "Test Ice Cloud");
    sc.cards(A, Hand, &["Test Frost Blot", "Test Deep Stone"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Blot").pay().pass_all();
    s.cast("Test Deep Stone").target_player(A).pay().pass_all();
    let made =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&o| s.st.object(o).is_token)
            .count();
    assert_eq!(made, 6);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(prevented(&s), 3);
}

#[test]
fn reject_partial_uses_wrong_players_and_extra_instructions() {
    for card in [
        MILL.replace("ReplacedTarget", "Opponent"),
        MILL.replace("ReplacedTarget", "You"),
        MILL.replace("DamageAmount/Twice", "DamageAmount/Minus.1"),
        MILL.replace("NumCards$ N", "NumCards$ N | SubAbility$ Then"),
        MILL.replace("ValidTarget$ You", "ValidTarget$ Creature"),
        MILL.replace("DB$ Mill", "DB$ Draw"),
        MILL.replace("AlwaysReplace$ True", "Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn exiling_top_cards_takes_them_from_the_prevention_controllers_library() {
    let cover = "Name:Test Cloud Fern\nManaCost:0\nTypes:Creature Plant\nPT:1/2\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | PreventionEffect$ True | AlwaysReplace$ True | ReplaceWith$ Fade | Description$ Text.\n\
        SVar:Fade:DB$ Dig | DigNum$ N | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Exile\n\
        SVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    let mut sc = scene(&[cover]);
    let fern = sc.card(B, Battlefield, "Test Cloud Fern");
    sc.card(A, Hand, "Test Deep Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Deep Stone")
        .target_object(fern)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.list(Library, B).len(), 7);
    assert_eq!(s.st.zones.list(Library, A).len(), 10);
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(s.st.object(fern).damage_marked, 0);
}

#[test]
fn token_count_uses_prevented_damage_even_if_fewer_counters_were_available() {
    let nest = "Name:Test Cloud Nest\nManaCost:0\nTypes:Creature Plant\nPT:0/5\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | PreventionEffect$ True | AlwaysReplace$ True | ReplaceWith$ Hatch | Description$ Text.\n\
        SVar:Hatch:DB$ RemoveCounter | CounterType$ P1P1 | CounterNum$ N | SubAbility$ Make\n\
        SVar:Make:DB$ Token | TokenAmount$ N | TokenScript$ test_bat\nSVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    for counters in [0, 1] {
        let mut sc = scene(&[nest]);
        let id = sc.card(B, Battlefield, "Test Cloud Nest");
        if counters != 0 {
            sc.counters(id, card_model::CounterKind::PlusOne, counters);
        }
        sc.card(A, Hand, "Test Deep Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Deep Stone").target_object(id).pay().pass_all();
        assert_eq!(
            s.st.object(id)
                .counters_of(card_model::CounterKind::PlusOne),
            0
        );
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&o| s.st.object(o).is_token)
                .count(),
            3
        );
        assert_eq!(prevented(&s), 3);
    }
    let bad = nest.replace("TokenAmount$ N", "TokenAmount$ 1");
    assert!(
        forge_test_blockers(&bad)
            .iter()
            .any(|b| b.contains("unequal counter and token amounts"))
    );
}
