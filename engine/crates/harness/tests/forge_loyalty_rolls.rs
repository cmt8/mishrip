//! D-2139. Loyalty table rows, resolution choices and additional uses.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mirror Dancer";
const FLOCK: &str = "SVar:Grow:DB$ PutCounter | CounterType$ LOYALTY | CounterNum$ 3 | SubAbility$ Spawn\n\
SVar:Spawn:DB$ Token | TokenAmount$ 2 | TokenScript$ test_moth | PumpKeywords$ Haste | PumpDuration$ EOT\n";
const RECOVER: &str = "SVar:Drop:DB$ RemoveCounter | CounterType$ LOYALTY | CounterNum$ 1 | SubAbility$ Retrieve\n\
SVar:Retrieve:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Mandatory$ True | ChangeType$ Card.YouOwn+cmcLE2 | Hidden$ True\n";
const STRIKE: &str = "SVar:Hit:DB$ DealDamage | NumDmg$ X | CardChoices$ Creature | PlayerChoices$ Player | SubAbility$ Lose\n\
SVar:X:Count$CardCounters.LOYALTY\n\
SVar:Lose:DB$ RemoveCounter | CounterType$ LOYALTY | CounterNum$ 2 | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n";
const EXTRA: &str = "SVar:Again:DB$ PutCounter | CounterType$ LOYALTY | SubAbility$ Extend\n\
SVar:Extend:DB$ Effect | StaticAbilities$ Uses | RememberObjects$ Self | ExileOnMoved$ Battlefield\n\
SVar:Uses:Mode$ NumLoyaltyAct | ValidCard$ Card.EffectSource | Additional$ 2 | OnlySourceAbs$ True | Description$ Text.\n";
const MOTH: &str = "Name:Test Prism Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:";
const GUARD: &str =
    "Name:Test Prism Guard\nManaCost:2\nTypes:Creature Cat\nPT:1/6\nK:Shroud\nOracle:Text.";
const BREAK: &str = "Name:Test Prism Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Prism Gift\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Planeswalker.YouCtrl | AddAbility$ Heal | Description$ Text.\n\
SVar:Heal:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const DRUM: &str = "Name:Test Prism Bell\nManaCost:0\nTypes:Artifact\nA:AB$ Effect | Cost$ T | StaticAbilities$ More | SpellDescription$ Text.\n\
SVar:More:Mode$ NumLoyaltyAct | ValidCard$ Planeswalker.YouCtrl | Additional$ 1 | Description$ Text.\nOracle:Text.";
fn table(rows: &str, links: &[&str]) -> String {
    format!(
        "Name:{NAME}\nManaCost:3 R\nTypes:Planeswalker Toy\nLoyalty:4\n\
    A:AB$ RollDice | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | ResultSubAbilities$ {rows} | SpellDescription$ Text.\n{}Oracle:Text.",
        links.concat()
    )
}
fn setup(script: &str, loyalty: u32, seed: u64) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[script, GUARD, BREAK, GRANT, DRUM], &[("test_moth", MOTH)]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.life(p, 20);
    }
    sc.turn(A, Step::PostcombatMain);
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, C::LOYALTY, loyalty);
    (sc, walker)
}
fn roll(s: &mut Script, id: ObjectId) {
    s.pick("roll",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && !ability.granted));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.last().unwrap().targets.iter().all(Vec::is_empty));
}
fn activations(s: &Script, id: ObjectId) -> Vec<bool> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ActivateAbility { source, ability } if *source == id => {
                Some(ability.granted)
            }
            _ => None,
        })
        .collect()
}
#[test]
fn complete_table_describes_all_rows_and_resolves_the_actual_die() {
    let card = table(
        "1-2:Grow,3:Drop,4-5:Hit,6:Again",
        &[FLOCK, RECOVER, STRIKE, EXTRA],
    );
    let (sc, id) = setup(&card, 4, 2139);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("a creature or player")
            && text.contains("two more times")
            && text.contains("haste"),
        "{text}"
    );
    roll(&mut s, id);
    s.pass_all();
    let result = s
        .events
        .iter()
        .find_map(|e| {
            if let Event::DiceRolled { natural, .. } = e {
                Some(natural[0])
            } else {
                None
            }
        })
        .unwrap();
    if matches!(result, 4 | 5) {
        s.pick("me", |_, o| *o == OptionDesc::Player { player: A });
    }
    assert_eq!(
        s.st.object(id).counters_of(C::LOYALTY),
        match result {
            1 | 2 => 7,
            3 => 3,
            4 | 5 => 2,
            6 => 5,
            _ => unreachable!(),
        }
    );
}
#[test]
fn damage_ignores_shroud_and_uses_loyalty_before_removing_counters() {
    let (mut sc, id) = setup(&table("Else:Hit", &[STRIKE]), 4, 1);
    let guard = sc.card(B, Battlefield, "Test Prism Guard");
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    roll(&mut s, id);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseDamageRecipient { amount: 4 });
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: A },
            OptionDesc::Player { player: B },
            OptionDesc::Card { card: guard }
        ]
    );
    assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 4);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("shrouded", |_, o| *o == OptionDesc::Card { card: guard });
        assert_eq!(g.st.object(guard).damage_marked, 4);
        assert_eq!(g.st.object(id).counters_of(C::LOYALTY), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_counter_is_enough_and_destroying_the_source_uses_its_last_loyalty() {
    for removed in [false, true] {
        let (mut sc, id) = setup(&table("Else:Hit", &[STRIKE]), 1, 2);
        sc.card(A, Hand, "Test Prism Crack");
        let mut s = Script::new(sc.build());
        roll(&mut s, id);
        if removed {
            s.cast("Test Prism Crack").target_object(id).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.still_there(id), !removed);
        s.pick("opponent", |_, o| *o == OptionDesc::Player { player: B });
        assert_eq!(s.st.player(B).life, 19);
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn mandatory_recovery_uses_current_graveyard_after_removal_without_targets() {
    for cards in [false, true] {
        let (mut sc, id) = setup(&table("Else:Drop", &[RECOVER]), 1, 3);
        sc.card(B, Graveyard, "Test Prism Guard");
        sc.card(A, Graveyard, NAME);
        if cards {
            sc.cards(A, Graveyard, &["Test Prism Guard", "Forest"]);
        }
        let mut s = Script::new(sc.build());
        roll(&mut s, id);
        s.pass_all();
        if cards {
            assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 0);
            assert_eq!(s.options().len(), 2);
            let card = s.find(A, Graveyard, "Test Prism Guard").unwrap();
            s.pick("return", |_, o| *o == OptionDesc::Card { card });
            assert!(s.find(A, Hand, "Test Prism Guard").is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(!s.st.still_there(id));
    }
}
#[test]
fn bonus_loyalty_and_haste_tokens_are_effects() {
    let (sc, id) = setup(&table("Else:Grow", &[FLOCK]), 4, 4);
    let mut s = Script::new(sc.build());
    roll(&mut s, id);
    assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 4);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 7);
    let tokens: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect();
    assert_eq!(tokens.len(), 2);
    assert!(
        tokens
            .iter()
            .all(|&id| chars(&s.st, id).has(Keyword::Haste))
    );
    s.pass_all().pass_all();
    assert!(
        tokens
            .iter()
            .all(|&id| !chars(&s.st, id).has(Keyword::Haste))
    );
}
#[test]
fn grant_is_scoped_to_one_ability_and_ends_at_cleanup() {
    let (mut sc, id) = setup(&table("Else:Again", &[EXTRA]), 4, 5);
    sc.card(A, Battlefield, "Test Prism Gift");
    let mut s = Script::new(sc.build());
    assert_eq!(activations(&s, id), [false, true]);
    roll(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(C::LOYALTY), 5);
    assert_eq!(activations(&s, id), [false]);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    // A new ordinary use on A's next turn must not leave an old bonus.
    for _ in 0..30 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, A);
    s.pick("ordinary granted ability",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.granted)).pass_all();
    assert!(activations(&s, id).is_empty());
}
#[test]
fn two_matching_rolls_stack_and_reserve_a_general_grant_for_another_ability() {
    let card = table("1-2:Again,3-6:Drop", &[EXTRA, RECOVER]);
    for seed in 0..300 {
        let (mut sc, id) = setup(&card, 8, seed);
        sc.card(A, Battlefield, "Test Prism Gift");
        sc.card(A, Battlefield, "Test Prism Bell");
        let mut s = Script::new(sc.build());
        s.activate("Test Prism Bell").pass_all();
        roll(&mut s, id);
        s.pass_all();
        if s.st.object(id).counters_of(C::LOYALTY) != 9 {
            continue;
        }
        assert_eq!(activations(&s, id), [false, true]);
        roll(&mut s, id);
        s.pass_all();
        if s.st.object(id).counters_of(C::LOYALTY) != 10 {
            continue;
        }
        // Two grants of two, less one reactivation so far.
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            for _ in 0..3 {
                assert_eq!(activations(g, id), [false, true]);
                roll(g, id);
                g.pass_all();
            }
        }
        if s.st.object(id).counters_of(C::LOYALTY) != 7 {
            continue;
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        s.pick("spend unrestricted use",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.granted)).pass_all();
        assert_eq!(s.st.player(A).life, 23);
        assert!(activations(&s, id).is_empty(), "seed {seed}");
        return;
    }
    panic!("no matching pair followed by three other rolls");
}
#[test]
fn reject_unrelated_or_partial_permissions_and_mixed_target_semantics() {
    let card = table("1-2:Again,3-6:Hit", &[EXTRA, STRIKE]);
    assert!(forge_test_blockers(&card).is_empty());
    for (from, to) in [
        ("OnlySourceAbs$ True", "OnlySourceAbs$ False"),
        ("Additional$ 2", "Additional$ 0"),
        ("Card.EffectSource", "Planeswalker.YouCtrl"),
        ("RememberObjects$ Self", "RememberObjects$ Targeted"),
        ("PlayerChoices$ Player", "PlayerChoices$ Opponent"),
        ("CardChoices$ Creature", "ValidTgts$ Creature"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("CounterNum$ 2", "CounterNum$ 2 | UpTo$ True"),
    ] {
        let bad = card.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
