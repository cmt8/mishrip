//! D-1756. See docs/rules-notes/d1756-delayed-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Shattered Mirror\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | ValidTgts$ Creature | RememberObjects$ Targeted | Triggers$ Listen | ExileOnMoved$ Battlefield | SpellDescription$ Text.\n\
SVar:Listen:Mode$ DamageDoneOnce | ValidTarget$ Card.IsRemembered | Execute$ Scatter | TriggerDescription$ Text.\n\
SVar:Scatter:DB$ DamageAll | DamageSource$ Remembered | ValidPlayers$ Player | ValidCards$ Creature.!IsRemembered | NumDmg$ Hits\n\
SVar:Hits:TriggerCount$DamageAmount\nOracle:Text.";
const NAME: &str = "Test Shattered Mirror";
const MOTH: &str = "Name:Test Hungry Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/2\nK:Lifelink\nK:Deathtouch\nOracle:Lifelink, deathtouch";
const FOX: &str = "Name:Test Fleet Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nOracle:";
const BIRD: &str =
    "Name:Test Shy Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/8\nK:Shroud\nOracle:Shroud";
const BOLT: &str = "Name:Test Glass Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 2 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Test Glass Ping\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 1 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Glass Ward\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | Amount$ 1 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Glass Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FLICKER: &str = "Name:Test Glass Step\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Send | SpellDescription$ Text.\n\
SVar:Send:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const PACK: &str = "Name:Test Glass Pack\nManaCost:0\nTypes:Instant\n\
A:SP$ EachDamage | DefinedDamagers$ Valid Creature.Fox+YouCtrl | ValidTgts$ Creature.YouDontCtrl | NumDmg$ Count$CardPower | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WATCH, MOTH, FOX, BIRD, BOLT, PING, WARD, TAKE, FLICKER, PACK,
            ],
            &[],
        ),
        1756,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn lethal_damage_uses_last_known_lifelink_and_deathtouch() {
    let mut sc = scene();
    let moth = sc.card(B, Battlefield, "Test Hungry Moth");
    sc.card(C, Battlefield, "Test Shy Owl");
    sc.card(A, Hand, "Test Glass Bolt");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("each other creature and each player") && words.contains("this turn"),
        "{words}"
    );
    s.cast(NAME).target_object(moth).pass_all();
    s.cast("Test Glass Bolt").target_object(moth).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    assert!(s.find(B, Graveyard, "Test Hungry Moth").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!(
            g.count(
                |e| matches!(e,Event::DamageDealt{source,amount:2,combat:false,..} if *source==moth)
            ),
            4
        );
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.player(B).life, 46);
        assert_eq!(g.st.player(C).life, 38);
        assert!(g.find(C, Graveyard, "Test Shy Owl").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn current_control_changes_lifelink_but_not_the_trigger_controller() {
    let mut sc = scene();
    let moth = sc.card(B, Battlefield, "Test Hungry Moth");
    sc.cards(A, Hand, &["Test Glass Ping", "Test Glass Theft"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(moth).pass_all();
    s.cast("Test Glass Ping").target_object(moth).pass_all();
    assert_eq!(s.st.stack[0].controller, A);
    s.cast("Test Glass Theft")
        .target_object(moth)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.st.object(moth).damage_marked, 1);
}
#[test]
fn only_actual_damage_counts_and_the_watch_expires_at_cleanup() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, "Test Fleet Fox");
    sc.cards(
        A,
        Hand,
        &[
            "Test Glass Ward",
            "Test Glass Ping",
            "Test Glass Ward",
            "Test Glass Bolt",
            "Test Glass Ping",
        ],
    );
    sc.card(B, Hand, "Test Glass Ping");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(fox).pass_all();
    s.cast("Test Glass Ward").target_object(fox).pass_all();
    s.cast("Test Glass Ping").target_object(fox).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Glass Ward").target_object(fox).pass_all();
    s.cast("Test Glass Bolt")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 39);
    s.cast("Test Glass Ping")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.object(fox).damage_marked, 2);
    for _ in 0..40 {
        if s.st.turn.step == Step::Upkeep {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.cast("Test Glass Ping").target_object(fox).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn blinking_before_resolution_invalidates_the_target_and_after_damage_includes_the_new_copy() {
    for before in [false, true] {
        let mut sc = scene();
        let fox = sc.card(B, Battlefield, "Test Fleet Fox");
        sc.cards(A, Hand, &["Test Glass Step", "Test Glass Ping"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(fox);
        if !before {
            s.pass_all()
                .cast("Test Glass Ping")
                .target_object(fox)
                .pass_all();
        }
        s.cast("Test Glass Step")
            .target_object(fox)
            .pass_all()
            .pass_all();
        let new = s.find(B, Battlefield, "Test Fleet Fox").unwrap();
        assert_ne!(new, fox);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(new).damage_marked, u32::from(!before));
        assert_eq!(s.st.player(A).life, if before { 40 } else { 39 });
    }
}
#[test]
fn simultaneous_sources_are_summed_once() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, "Test Fleet Fox");
    sc.cards(A, Battlefield, &["Test Fleet Fox"; 2]);
    sc.card(A, Hand, "Test Glass Pack");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(fox).pass_all();
    s.cast("Test Glass Pack").target_object(fox).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 36);
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn a_second_watch_chains_until_both_creatures_die() {
    let mut sc = scene();
    let f = sc.card(B, Battlefield, "Test Fleet Fox");
    let g = sc.card(C, Battlefield, "Test Fleet Fox");
    sc.cards(A, Hand, &[NAME, "Test Glass Ping"]);
    let mut s = Script::new(sc.build());
    for id in [f, g] {
        s.cast(NAME).target_object(id).pass_all();
    }
    s.cast("Test Glass Ping").target_object(f).pass_all();
    for _ in 0..6 {
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.st.player(B).life, 34);
}
#[test]
fn unsupported_source_event_or_recipients_stay_blocked() {
    for bad in [
        WATCH.replace("DamageDoneOnce", "DamageDone"),
        WATCH.replace("Card.IsRemembered", "Creature"),
        WATCH.replace("DamageSource$ Remembered", "DamageSource$ Self"),
        WATCH.replace("TriggerCount$DamageAmount", "Count$CardPower"),
        WATCH.replace("ValidPlayers$ Player", "ValidPlayers$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
