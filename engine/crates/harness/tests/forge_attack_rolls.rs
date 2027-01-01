//! D-1330. Roll separately and protect all opponents tied for the highest result.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ROLL: &str = "Name:Test Gust Drake\nManaCost:2\nTypes:Creature Drake\nPT:2/3\nK:Haste\n\
 S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ Text.\n\
 T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Race | TriggerDescription$ Text.\n\
 SVar:Race:DB$ RollDice | Defined$ Player | Sides$ 20 | RememberHighestPlayer$ True | SubAbility$ Bind\n\
 SVar:Bind:DB$ Effect | StaticAbilities$ Guard | RememberObjects$ Player.Opponent+IsRemembered | Duration$ UntilEndOfCombat | SubAbility$ End\n\
 SVar:Guard:Mode$ CantAttack | ValidCard$ Card.EffectSource | Target$ Player.IsRemembered,Planeswalker.RememberedPlayerCtrl | Description$ Text.\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Haste";
const WALKER: &str = "Name:Test Gust Rider\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Gust Siege\nManaCost:1\nTypes:Battle Siege\nDefense:4\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Gust Bay\nManaCost:no cost\nColors:blue\nTypes:Creature Wizard\nPT:1/2\nOracle:";
const BEAR: &str =
    "Name:Test Gust Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nK:Haste\nOracle:Haste";
const GUIDE: &str = "Name:Test Loaded Charm\nManaCost:1\nTypes:Artifact\n\
 R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
 SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
fn scene(seed: u64, sides: u16) -> (Scenario, ObjectId) {
    let rule = ROLL.replace("Sides$ 20", &format!("Sides$ {sides}"));
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&rule, WALKER, BEAR, SIEGE, GUIDE], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
    }
    let id = sc.card(A, Battlefield, "Test Gust Drake");
    (sc, id)
}
fn dice(s: &Script) -> Vec<(PlayerId, u32)> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player, natural, ..
            } => {
                assert_eq!(natural.len(), 1);
                Some((*player, natural[0]))
            }
            _ => None,
        })
        .collect()
}
#[test]
fn only_opponents_tied_for_highest_and_their_walkers_are_protected() {
    let mut seen = [false; 3];
    for seed in 1..=32 {
        let (mut sc, attacker) = scene(seed, 20);
        let walker = sc.card(B, Battlefield, "Test Gust Rider");
        sc.counters(walker, K::LOYALTY, 3);
        let bear = sc.card(A, Battlefield, "Test Gust Bear");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            text.contains("d20") && text.contains("planeswalkers"),
            "{text}"
        );
        s.pass_all().pass_all();
        let rolls = dice(&s);
        assert_eq!(rolls.iter().map(|x| x.0).collect::<Vec<_>>(), [A, B, C]);
        let high = rolls.iter().map(|x| x.1).max().unwrap();
        let safe = |p: PlayerId| rolls[p.index()].1 == high;
        for p in [A, B, C] {
            seen[p.index()] |= safe(p);
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        // The declaration asks about one creature at a time.
        let mut options = Vec::new();
        while s.kind() == ChoiceKind::DeclareAttackers {
            options.extend_from_slice(s.options());
            s.respond(Response::Pick(vec![0]));
        }
        for defender in [B, C] {
            assert_eq!(
                options.contains(&OptionDesc::Attack { attacker, defender }),
                !safe(defender)
            );
            assert!(options.contains(&OptionDesc::Attack {
                attacker: bear,
                defender
            }));
        }
        assert_eq!(
            options.contains(&OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker
            }),
            !safe(B)
        );
    }
    assert_eq!(seen, [true; 3]);
}
#[test]
fn a_tie_including_you_protects_both_opponents_but_the_battle_is_still_legal() {
    let (mut sc, attacker) = scene(1330, 1);
    let battle = sc.card(A, Battlefield, "Test Gust Siege");
    sc.counters(battle, K::DEFENSE, 4);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.options(), [OptionDesc::AttackBattle { attacker, battle }]);
    s.respond(Response::Pick(vec![0]));
    for _ in 0..10 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert!(s.st.lasting.is_empty());
}
#[test]
fn opposing_player_controls_a_tied_extra_die_choice_and_only_retained_dice_count() {
    let (mut sc, _) = scene(1330, 1);
    sc.card(B, Battlefield, "Test Loaded Charm");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::IgnoreLowest);
    assert_eq!(s.who(), B);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![1]));
    assert_eq!(dice(&s), [(A, 1), (B, 1), (C, 1)]);
    assert_eq!(
        s.count(|e| matches!(e, Event::DieIgnored { player: B, .. })),
        1
    );
    s.pass_all();
    assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
}
#[test]
fn reject_other_players_results_defenders_and_durations() {
    for (x, y) in [
        ("Defined$ Player", "Defined$ Opponent"),
        ("Sides$ 20", "Sides$ 0"),
        (
            "RememberHighestPlayer$ True",
            "RememberHighestPlayer$ False",
        ),
        ("UntilEndOfCombat", "UntilEndOfTurn"),
        ("Planeswalker.", "Permanent."),
        ("Card.EffectSource", "Creature.YouCtrl"),
        ("Player.Opponent+IsRemembered", "Player.IsRemembered"),
    ] {
        assert!(!forge_test_blockers(&ROLL.replace(x, y)).is_empty(), "{x}");
    }
}
