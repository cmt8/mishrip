//! D-2327. See docs/rules-notes/d2327-coin-destruction.md.
use ai::HeuristicAgent;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::{ActionResult, GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHOW: &str = "Name:Test Stage Master
ManaCost:0
Types:Creature Demon
PT:4/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tour | TriggerDescription$ Text.
SVar:Tour:DB$ RepeatEach | RepeatCards$ Creature.nonDemon+nonDevil+nonImp | Zone$ Battlefield | UseImprinted$ True | RepeatSubAbility$ Toss | SubAbility$ Sweep
SVar:Toss:DB$ FlipCoin | NoCall$ True | TailsSubAbility$ Mark
SVar:Mark:DB$ Pump | Defined$ Imprinted | RememberObjects$ Imprinted
SVar:Sweep:DB$ DestroyAll | ValidCards$ Creature.IsRemembered | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const PENNY: &str = "Name:Test Penny\nManaCost:1\nTypes:Artifact\nS:Mode$ FlipCoinDoubler | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Mirror\nManaCost:2\nTypes:Artifact\nT:Mode$ FlippedCoin | ValidPlayer$ Opponent | ValidResult$ Win | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const DEVIL: &str = "Name:Test Jester\nManaCost:1\nTypes:Creature Devil\nPT:1/1\nOracle:Text.";
const IMP: &str = "Name:Test Acrobat\nManaCost:1\nTypes:Creature Imp\nPT:1/1\nOracle:Text.";
const BEAR: &str =
    "Name:Test Performer\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nK:Shroud\nOracle:Text.";
const WITNESS: &str = "Name:Test Witness
ManaCost:1
Types:Creature Spirit
PT:1/1
T:Mode$ ChangesZone | ValidCard$ Creature.Other+YouCtrl | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ GainLife | LifeAmount$ 1
Oracle:Text.";
const ROCK: &str =
    "Name:Test Sculpture\nManaCost:1\nTypes:Creature Golem\nPT:1/1\nK:Indestructible\nOracle:Text.";

fn scene(seed: u64, doubled: bool) -> (Script, [ObjectId; 4]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHOW, PENNY, WATCH, DEVIL, IMP, BEAR, ROCK, WITNESS], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for who in [A, B] {
        sc.library(who, "Forest", 8);
    }
    sc.card(A, Hand, "Test Stage Master");
    sc.card(B, Battlefield, "Test Mirror");
    sc.card(A, Battlefield, "Test Jester");
    sc.card(B, Battlefield, "Test Acrobat");
    if doubled {
        sc.card(A, Battlefield, "Test Penny");
    }
    let eligible = [
        sc.card(A, Battlefield, "Test Performer"),
        sc.card(
            B,
            Battlefield,
            if doubled {
                "Test Performer"
            } else {
                "Test Witness"
            },
        ),
        sc.card(B, Battlefield, "Test Performer"),
        sc.card(B, Battlefield, "Test Sculpture"),
    ];
    let mut s = Script::new(sc.build());
    s.cast("Test Stage Master").pass_all();
    (s, eligible)
}

fn sample(s: &Script, n: usize) -> Vec<bool> {
    let mut st = s.st.clone();
    (0..n)
        .map(|_| {
            matches!(
                execute(&mut st, GameAction::Random { below: 2 }),
                ActionResult::Random(0)
            )
        })
        .collect()
}

fn kept(s: &Script) -> Vec<bool> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::CoinFlipped {
                player,
                heads,
                called_heads,
            } = e
            {
                assert_eq!((*player, *called_heads), (A, None));
                Some(*heads)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn one_uncalled_flip_per_eligible_creature_precedes_a_single_sweep() {
    for seed in 0..40 {
        let (mut s, eligible) = scene(seed, false);
        let expected = sample(&s, 4);
        if expected[1..] != [false, false, false] {
            continue;
        }
        s.pass_all();
        assert_eq!(kept(&s), expected);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, B));
        s.respond(Response::Order(vec![0, 1]));
        // The first dying creature saw the second one die alongside it.
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 41);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.objects.contains_key(&eligible[0]), expected[0]);
        assert!(!s.st.objects.contains_key(&eligible[1]));
        assert!(!s.st.objects.contains_key(&eligible[2]));
        assert!(s.st.objects.contains_key(&eligible[3]));
        for (owner, name) in [
            (A, "Test Stage Master"),
            (A, "Test Jester"),
            (B, "Test Acrobat"),
        ] {
            assert!(s.find(owner, Battlefield, name).is_some());
        }
        return;
    }
    panic!("expected a sweep");
}

#[test]
fn mixed_pairs_keep_independent_results_with_the_fixed_faces_visible_after_reload() {
    for seed in 0..40 {
        let (mut s, eligible) = scene(seed, true);
        let raw = sample(&s, 8);
        let mut fixed = Vec::new();
        let mut mixed = Vec::new();
        for (pair, card) in raw.as_chunks::<2>().0.iter().zip(eligible) {
            if pair[0] == pair[1] {
                fixed.push((card, pair[0]));
            } else {
                mixed.push(OptionDesc::Card { card });
            }
        }
        if mixed.len() < 2
            || mixed[0] != (OptionDesc::Card { card: eligible[0] })
            || fixed.is_empty()
        {
            continue;
        }
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseTails, A));
        assert_eq!(s.options(), mixed);
        assert!(kept(&s).is_empty());
        let v = player_view(&s.st, A);
        assert_eq!(v.public_coin_faces, fixed);
        let prompt = decision_prompt(&v, s.decision());
        for &(id, heads) in &fixed {
            assert!(
                prompt.contains(&format!(
                    "(#{}) keeps {}",
                    id.0,
                    if heads { "heads" } else { "tails" }
                )),
                "{prompt}"
            );
        }
        let answer = Response::Pick((1..mixed.len()).collect());
        let mut bot = HeuristicAgent::new(2327, s.st.catalog.clone());
        assert_eq!(bot.decide(&v, s.decision()), answer);
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            assert_eq!(player_view(&g.st, A).public_coin_faces, fixed);
            g.respond(answer.clone());
            let expected = eligible.map(|id| {
                fixed
                    .iter()
                    .find(|(card, _)| *card == id)
                    .map_or(id == eligible[0], |(_, heads)| *heads)
            });
            assert_eq!(kept(g), expected);
            if g.kind() == ChoiceKind::OrderGraveyard {
                g.respond(Response::Order(vec![1, 0]));
            }
            for (&id, heads) in eligible.iter().zip(expected) {
                assert_eq!(g.st.objects.contains_key(&id), heads || id == eligible[3]);
            }
            assert!(g.st.stack.is_empty());
            assert!(player_view(&g.st, A).public_coin_faces.is_empty());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(&s.events[mark..], replay.events);
        return;
    }
    panic!("expected both mixed and fixed groups");
}

#[test]
fn only_uncalled_permanent_groups_with_exact_tails_memory_compile() {
    let base = SHOW.replace("Creature.nonDemon+nonDevil+nonImp", "Creature");
    assert!(forge_test_blockers(&base).is_empty());
    for bad in [
        base.replace("NoCall$ True", "NoCall$ False"),
        base.replace("TailsSubAbility", "HeadsSubAbility"),
        base.replace("Creature.IsRemembered", "Creature"),
        base.replace("RememberObjects$ Imprinted", "RememberObjects$ Self"),
        base.replace("ClearRemembered$ True", "ClearImprinted$ True"),
        base.replace("Zone$ Battlefield", "Zone$ Graveyard"),
        base.replace("DB$ FlipCoin", "DB$ FlipCoin | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
