//! D-710. See docs/rules-notes/d710-parley.md.
use card_model::{AbilityDef, CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::Green, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Open Council";
const PARLEY: &str = "Name:Test Open Council\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
A:AB$ PeekAndReveal | Cost$ T | PrecostDesc$ Parley — | Defined$ Player | RememberRevealed$ True | SubAbility$ Reward | SpellDescription$ Text.\n\
SVar:Reward:DB$ Mana | Produced$ G | Amount$ N | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | LifeAmount$ N | SubAbility$ Draw\n\
SVar:Draw:DB$ Draw | Defined$ Player | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
SVar:N:Remembered$Valid Card.nonLand\nOracle:Parley — {T}: Reveal cards. Add {G} and gain life. Each player draws a card.";
const REPLY: &str = "Name:Test Quick Retort\nManaCost:0\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Draw a card.";
const SPELL: &str = "Name:Test Patient Bear\nManaCost:G G\nTypes:Creature Bear\nPT:2/2\nOracle:";
fn arrival(reward: &str) -> String {
    let rest = PARLEY.split_once("SVar:Draw:").unwrap().1;
    format!(
        "Name:Test Arrival\nManaCost:0\nTypes:Creature Elf\nPT:1/1\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Show | TriggerDescription$ Text.\n\
SVar:Show:DB$ PeekAndReveal | Defined$ Player | RememberRevealed$ True | SubAbility$ Reward\n\
SVar:Reward:DB$ {reward} | SubAbility$ Draw\nSVar:Draw:{}Oracle:When this enters, reveal cards. Each player draws a card.",
        rest.split_once("Oracle:").unwrap().0
    )
}
fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[PARLEY, SPELL, REPLY, extra],
            &[
                (
                    "test_relic",
                    "Name:Test Relic\nManaCost:no cost\nTypes:Artifact\nOracle:",
                ),
                (
                    "c_a_clue_draw",
                    "Name:Test Clue\nManaCost:no cost\nTypes:Artifact Clue\nOracle:",
                ),
            ],
        ),
        710,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
const COUNTER: &str = "PutCounter | CounterNum$ N | CounterType$ P1P1";
#[test]
fn cr_605_1a_answer_the_activation_before_it_counts_cards_or_adds_mana() {
    let mut sc = scene(&arrival(COUNTER));
    let src = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Patient Bear");
    sc.card(B, Hand, "Test Quick Retort");
    for p in [A, B, C] {
        sc.card(p, Library, "Test Patient Bear");
    }
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(src);
    assert!(matches!(
        def.abilities.as_slice(),
        [AbilityDef::Activated { .. }]
    ));
    let words = rules_text(def).join(" ");
    assert!(
        words.contains("Parley — {T}: Each player reveals")
            && words.contains("add {G}")
            && words.contains("Then each player draws"),
        "{words}"
    );
    assert!(!s.can_cast("Test Patient Bear"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==src)));
    let before = s.st.player(A).life;
    s.activate(NAME).pass();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    s.cast("Test Quick Retort").pass_all();
    assert!(s.find(B, Hand, "Test Patient Bear").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let start = g.events.len();
        g.pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 2);
        assert_eq!(g.st.player(A).life, before + 2);
        let steps: Vec<_> = g.events[start..]
            .iter()
            .filter_map(|e| match e {
                Event::Revealed { player, .. } => Some((false, *player)),
                Event::Drew { player, .. } => Some((true, *player)),
                _ => None,
            })
            .collect();
        assert_eq!(
            steps,
            [
                (false, A),
                (false, B),
                (false, C),
                (true, A),
                (true, B),
                (true, C)
            ]
        );
        g.cast("Test Patient Bear").pass_all();
        assert!(g.find(A, Battlefield, "Test Patient Bear").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_121_2c_zero_nonlands_still_causes_everyone_to_draw() {
    let mut sc = scene(&arrival(COUNTER));
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let before = s.st.player(A).life;
    s.activate(NAME).pass_all();
    assert_eq!(s.st.player(A).life, before);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 3);
}

#[test]
fn cr_608_2c_the_same_count_applies_to_counters_tapped_tokens_and_investigations() {
    for reward in [
        COUNTER,
        "Token | TokenScript$ test_relic | TokenAmount$ N | TokenTapped$ True",
        "Investigate | Num$ N",
    ] {
        let mut sc = scene(&arrival(reward));
        sc.card(A, Hand, "Test Arrival");
        for p in [B, C] {
            sc.card(p, Library, NAME);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Arrival").pass_all().pass_all();
        let src = s.find(A, Battlefield, "Test Arrival").unwrap();
        if reward == COUNTER {
            assert_eq!(s.st.object(src).counters_of(CounterKind::PlusOne), 2);
        } else if reward.starts_with("Token") {
            assert_eq!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| s.name(id) == "Test Relic" && s.st.object(id).tapped)
                    .count(),
                2
            );
        } else {
            assert_eq!(
                s.count(|e| matches!(e, Event::Investigated { player: A, .. })),
                2
            );
        }
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 3);
    }
}
#[test]
fn reject_inconsistent_counts_or_missing_draw() {
    for bad in [
        PARLEY.replace("Card.nonLand", "Land"),
        PARLEY.replace("LifeAmount$ N", "LifeAmount$ 1"),
        PARLEY.replace("DB$ Draw | Defined$ Player", "DB$ Draw | Defined$ You"),
        PARLEY.replace("Produced$ G", "Produced$ Any"),
        PARLEY.replace("RememberRevealed$ True", "RememberRevealed$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
