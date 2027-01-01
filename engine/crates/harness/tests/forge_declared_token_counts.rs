//! D-2451. CR 508.1, 508.3, 508.4, 603.2c, 603.7b and 603.7e.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Trial Muster";
const WATCH:&str = "Name:Trial Muster
ManaCost:2 W
Types:Legendary Planeswalker Ajani
Loyalty:1
A:AB$ Effect | Planeswalker$ True | Cost$ SubCounter<1/LOYALTY> | Triggers$ Rise | SpellDescription$ Text.
SVar:Rise:Mode$ AttackersDeclared | ValidAttackers$ Creature.!token | TriggerZones$ Command | Execute$ Add
SVar:Add:DB$ Token | TokenAmount$ Total | TokenScript$ trial_muster_fox | TokenOwner$ You | TokenTapped$ True | TokenAttacking$ True
SVar:Total:TriggerObjectsAttackers$Valid Creature.!token
Oracle:Create tapped and attacking Fox tokens for each nontoken attacker this turn.";
const TOKEN: (&str, &str) = (
    "trial_muster_fox",
    "Name:Trial Fox\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:Text.",
);
const BEAR: &str =
    "Name:Trial Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nK:Vigilance\nOracle:Vigilance";
const BACK: &str = "Name:Trial Reset\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Trial Pact\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\nOracle:Creatures can't attack you.";
const AGAIN: &str = "Name:Trial Repeat\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, BEAR, BACK, LOCK, AGAIN], &[TOKEN]),
        2451,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Plains", 8);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 1);
    sc
}
fn attack(s: &mut Script, ids: &[ObjectId]) {
    s.pass_all().pass_all();
    for &attacker in ids {
        s.pick("declare", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
fn defend(s: &mut Script, p: PlayerId) {
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    s.pick(
        "destination",
        |_, o| matches!(o,OptionDesc::Attack{defender,..}if *defender==p),
    );
}
#[test]
fn mixed_declaration_counts_attackers_that_left_and_assigns_each_new_attacker_independently() {
    let mut sc = scene(WATCH);
    let ids = sc.cards(A, Battlefield, &["Trial Bear"; 3]);
    sc.st.objects.get_mut(&ids[1]).unwrap().is_token = true;
    sc.card(C, Battlefield, "Trial Pact");
    sc.card(A, Hand, "Trial Reset");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let desc = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        desc.contains("nontoken") && desc.contains("attacking"),
        "{desc}"
    );
    s.activate(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    attack(&mut s, &ids);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 2);
    s.cast("Trial Reset")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    defend(&mut s, C);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        defend(g, B);
        assert!(g.st.stack.is_empty());
        let soldiers =
            g.st.combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .filter(|a| g.name(a.attacker) == "Trial Fox")
                .map(|a| {
                    assert!(g.st.object(a.attacker).tapped);
                    a.defender
                })
                .collect::<Vec<_>>();
        assert_eq!(soldiers.len(), 2);
        assert!(soldiers.contains(&C) && soldiers.contains(&B));
        assert!(g.st.player(C).attacked_by_this_turn.is_empty());
    }
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
}
#[test]
fn token_attackers_only_trigger_a_token_group() {
    for token in [true, false] {
        let watch = if token {
            WATCH
                .replace("!token", "token")
                .replace("nontoken attacker", "token attacker")
        } else {
            WATCH.to_string()
        };
        let mut sc = scene(&watch);
        let id = sc.card(A, Battlefield, "Trial Bear");
        sc.st.objects.get_mut(&id).unwrap().is_token = true;
        let mut s = Script::new(sc.build());
        s.activate(NAME).pass_all();
        attack(&mut s, &[id]);
        assert_eq!(s.st.stack.len(), usize::from(token));
        if token {
            s.pass_all();
            defend(&mut s, B);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
        }
    }
}
fn until_main(s: &mut Script, seat: PlayerId, main: Step) {
    for _ in 0..90 {
        match s.kind() {
            ChoiceKind::Priority if (s.st.turn.active, s.st.turn.step) == (seat, main) => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("missed main phase");
}
#[test]
fn each_combat_in_the_turn_triggers_once_then_the_watcher_expires() {
    let mut sc = scene(WATCH);
    let id = sc.card(A, Battlefield, "Trial Bear");
    sc.card(A, Hand, "Trial Repeat");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pass_all().cast("Trial Repeat").pass_all();
    for _ in 0..2 {
        attack(&mut s, &[id]);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        defend(&mut s, B);
        until_main(&mut s, A, Step::PostcombatMain);
    }
    until_main(&mut s, A, Step::PrecombatMain);
    attack(&mut s, &[id]);
    assert!(s.st.stack.is_empty());
}
#[test]
fn narrower_and_unrelated_counts_stay_blocked() {
    let gain=WATCH.replace("Token | TokenAmount$ Total | TokenScript$ trial_muster_fox | TokenOwner$ You | TokenTapped$ True | TokenAttacking$ True","GainLife | LifeAmount$ Total");
    assert_eq!(forge_test_blockers(&gain), Vec::<String>::new());
    for bad in [
        gain.replace("Valid Creature.!token", "Valid Creature.token"),
        gain.replace("Valid Creature.!token", "Valid Creature.!token+withFlying"),
        gain.replace(
            "ValidAttackers$ Creature.!token",
            "ValidAttackers$ Creature",
        ),
        gain.replace(
            "ValidAttackers$ Creature.!token",
            "ValidAttackers$ Creature.withFlying",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
