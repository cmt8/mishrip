//! D-1390. See docs/rules-notes/d1390-token-attack-history.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Roost\nManaCost:4\nTypes:Artifact\n\
 T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.token+YouCtrl | Execute$ TurnUp | AttackedTarget$ Player | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:TurnUp:DB$ Dig | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Access | SubAbility$ Clean | ExileOnMoved$ Exile | Duration$ Permanent\n\
 SVar:Access:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | CheckSVar$ History | Description$ Text.\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:History:Count$CreaturesAttackedThisTurn Creature.token\n\
 Oracle:Whenever one or more tokens you control attack a player, exile the top card of your library. During any turn you attacked with a token, you may play that card.";
const TOKEN: (&str, &str) = (
    "test_moth",
    "Name:Test Moth Token\nManaCost:no cost\nColors:blue\nTypes:Creature Insect\nPT:1/1\nOracle:",
);
const BEAR: &str = "Name:Test Shore Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nOracle:";
const RUSH: &str = "Name:Test Sky Rush\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_moth | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test Warm Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Rewind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PW: &str = "Name:Test Moth Captain\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, BEAR, RUSH, FLASH, BACK, PW], &[TOKEN]),
        1390,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let watch = sc.card(A, Battlefield, "Test Roost");
    (sc, watch)
}
fn bear_copy(sc: &mut Scenario) -> ObjectId {
    let id = sc.card(A, Battlefield, "Test Shore Bear");
    sc.st.objects.get_mut(&id).unwrap().is_token = true;
    id
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attacker", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}")
}
#[test]
fn per_player_trigger_remembers_each_card_and_obeys_normal_timing() {
    let (mut sc, watch) = scene();
    let copies: [_; 3] = std::array::from_fn(|_| bear_copy(&mut sc));
    sc.card(A, Library, "Test Shore Bear");
    sc.card(A, Library, "Test Warm Breeze");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        words.contains("During any turn you attacked with a token, you may play that card"),
        "{words}"
    );
    s.pass_all();
    attack(&mut s, copies[0], B);
    attack(&mut s, copies[1], B);
    attack(&mut s, copies[2], C);
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(!s.can_cast("Test Shore Bear"));
    s.cast("Test Warm Breeze").pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    until(&mut s, A, Step::PostcombatMain);
    s.cast("Test Shore Bear").pay().pass_all();
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn losing_both_objects_before_the_trigger_resolves_still_permits_a_land_play() {
    let (mut sc, watch) = scene();
    let id = bear_copy(&mut sc);
    sc.cards(A, Hand, &["Test Rewind"; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, id, B);
    for gone in [watch, id] {
        s.cast("Test Rewind").target_object(gone).pay().pass_all();
    }
    assert!(s.st.zones.battlefield.is_empty());
    s.pass_all();
    let land = s.find(A, Exile, "Forest").unwrap();
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: land }));
    until(&mut s, A, Step::PostcombatMain);
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: land });
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn a_later_attack_on_a_planeswalker_renews_the_permission_without_triggering() {
    for remove in [false, true] {
        let (mut sc, watch) = scene();
        let copy = bear_copy(&mut sc);
        let walker = sc.card(B, Battlefield, "Test Moth Captain");
        sc.counters(walker, CounterKind::LOYALTY, 4);
        sc.card(A, Library, "Test Warm Breeze");
        sc.card(A, Hand, "Test Rewind");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, copy, C);
        s.pass_all();
        if remove {
            s.cast("Test Rewind").target_object(watch).pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert!(g.can_cast("Test Warm Breeze"));
            until(g, B, Step::PrecombatMain);
            assert!(!g.st.player(A).attacked_with_token_this_turn);
            until(g, A, Step::BeginningOfCombat);
            assert!(!g.can_cast("Test Warm Breeze"));
            g.pass_all().pick("attack walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker: copy,
                    planeswalker: walker,
                }
            });
            assert!(g.st.stack.is_empty());
            g.cast("Test Warm Breeze").pay().pass_all();
            assert_eq!(g.st.player(A).life, 42);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_nontoken_attack_and_an_entering_attacker_do_not_count() {
    let (mut sc, _) = scene();
    let id = sc.card(A, Battlefield, "Test Shore Bear");
    sc.card(A, Hand, "Test Sky Rush");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, id, B);
    s.cast("Test Sky Rush").pay().pass_all();
    s.pick("join", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
    assert!(!s.st.player(A).attacked_with_token_this_turn);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_other_comparisons_and_filters() {
    for bad in [
        WATCH.replace(
            "CheckSVar$ History",
            "CheckSVar$ History | SVarCompare$ GE2",
        ),
        WATCH.replace("ThisTurn Creature.token", "ThisTurn Creature.nonToken"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
