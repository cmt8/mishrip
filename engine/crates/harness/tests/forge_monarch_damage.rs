//! D-2342. See docs/rules-notes/d2342-monarch-damage.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Palace Keeper";
const KEEPER: &str = "Name:Test Palace Keeper\nManaCost:0\nTypes:Creature Human\nPT:2/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rule | TriggerDescription$ Text.\n\
 SVar:Rule:DB$ BecomeMonarch\n\
 R:Event$ LifeReduced | ValidPlayer$ You | IsDamage$ True | Monarch$ True | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const CROWN: &str = "Name:Test Palace Order\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player\nOracle:Text.";
const STRIKE: &str = "Name:Test Palace Strike\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4\nOracle:Text.";
const LOSS: &str = "Name:Test Palace Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2\nOracle:Text.";
const KILL: &str = "Name:Test Palace Trap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const DOUBLE: &str = "Name:Test Palace Fee\nManaCost:2\nTypes:Artifact\n\
 R:Event$ LifeReduced | ActiveZones$ Battlefield | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Pay | Description$ Text.\n\
 SVar:Pay:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
const KNIGHT: &str = "Name:Test Palace Knight\nManaCost:2\nTypes:Legendary Creature Knight\nPT:3/3\nK:Lifelink\nOracle:Text.";
const SNAKE: &str =
    "Name:Test Palace Snake\nManaCost:2\nTypes:Creature Snake\nPT:2/2\nK:Infect\nOracle:Text.";
const LINK: &str = "Name:Test Palace Veil\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.EnchantedBy | DamageTarget$ ReplacedTargetController | ReplaceWith$ Redirect\n\
 SVar:Redirect:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedTargetController\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                KEEPER, CROWN, STRIKE, LOSS, KILL, DOUBLE, KNIGHT, SNAKE, LINK,
            ],
            &[],
        ),
        2342,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Palace Order",
            "Test Palace Strike",
            "Test Palace Strike",
            "Test Palace Toll",
            "Test Palace Trap",
        ],
    );
    sc
}
fn attack(g: &mut Script, attacker: ObjectId) {
    g.cast("Test Palace Order").target_player(B).pass_all();
    assert_eq!(g.st.monarch, Some(B));
    g.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while g.kind() == ChoiceKind::DeclareBlockers {
        g.respond(Response::Pick(vec![]));
    }
    g.pass_all();
}
#[test]
fn damage_still_counts_for_lifelink_commanders_and_monarch_transfer() {
    let mut sc = scene();
    sc.card(B, Battlefield, NAME);
    let attacker = sc.commander(A, Battlefield, "Test Palace Knight");
    let mut g = Script::new(sc.build());
    attack(&mut g, attacker);
    assert_eq!(g.st.player(A).life, 43);
    assert_eq!(g.st.player(B).life, 40);
    assert_eq!(
        g.st.player(B)
            .commander_damage
            .values()
            .copied()
            .sum::<u32>(),
        3
    );
    assert_eq!(
        g.count(|e| matches!(
            e,
            Event::DamageDealt {
                amount: 3,
                combat: true,
                ..
            }
        )),
        1
    );
    assert_eq!(g.count(|e| matches!(e, Event::DamagePrevented { .. })), 0);
    assert_eq!(g.st.monarch, Some(B));
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.cast("Test Palace Strike").target_player(B).pass_all();
        assert_eq!(game.st.player(B).life, 40);
        game.pass_all();
        assert_eq!(game.st.monarch, Some(A));
        game.cast("Test Palace Strike").target_player(B).pass_all();
        assert_eq!(game.st.player(B).life, 36);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_life_loss_event_to_replace_but_direct_loss_is_still_doubled() {
    let mut sc = scene();
    sc.card(B, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Palace Fee");
    let mut g = Script::new(sc.build());
    g.cast("Test Palace Order").target_player(B).pass_all();
    g.cast("Test Palace Strike").target_player(B).pass_all();
    assert_eq!(g.st.player(B).life, 40);
    g.cast("Test Palace Toll").target_player(B).pass_all();
    assert_eq!(g.st.player(B).life, 36);
    g.cast("Test Palace Trap").target(NAME).pass_all();
    assert_eq!(g.st.monarch, Some(B));
    g.cast("Test Palace Strike").target_player(B).pass_all();
    assert_eq!(g.st.player(B).life, 28);
}
#[test]
fn entering_does_not_enable_the_rule_until_the_monarch_trigger_resolves() {
    let mut sc = scene();
    let id = sc.card(A, Hand, NAME);
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        text.contains("monarch") && text.contains("doesn't cause you to lose life"),
        "{text}"
    );
    g.cast(NAME)
        .pass_all()
        .cast("Test Palace Strike")
        .target_player(A)
        .pass_all();
    assert_eq!(g.st.player(A).life, 36);
    g.pass_all();
    assert_eq!(g.st.monarch, Some(A));
    g.cast("Test Palace Strike").target_player(A).pass_all();
    assert_eq!(g.st.player(A).life, 36);
}
#[test]
fn apply_the_rule_to_the_player_receiving_redirected_damage() {
    let mut sc = scene();
    let host = sc.card(B, Battlefield, NAME);
    let link = sc.card(A, Battlefield, "Test Palace Veil");
    sc.attach(link, host);
    let mut g = Script::new(sc.build());
    g.cast("Test Palace Order").target_player(B).pass_all();
    g.cast("Test Palace Strike").target_object(host).pass_all();
    assert_eq!(
        g.count(|e| matches!(
            e,
            Event::DamageDealt {
                target: DamageTarget::Player(B),
                amount: 4,
                ..
            }
        )),
        1
    );
    assert_eq!(g.st.player(B).life, 40);
}
#[test]
fn infect_still_gives_poison() {
    let mut sc = scene();
    sc.card(B, Battlefield, NAME);
    let attacker = sc.card(A, Battlefield, "Test Palace Snake");
    let mut g = Script::new(sc.build());
    attack(&mut g, attacker);
    assert_eq!(g.st.player(B).counters_of(CounterKind::POISON), 2);
}
#[test]
fn reject_other_scopes_and_extra_conditions() {
    for bad in [
        KEEPER.replace("Monarch$ True", "Monarch$ False"),
        KEEPER.replace("IsDamage$ True", "IsDamage$ False"),
        KEEPER.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        KEEPER.replace("Layer$ CantHappen", "Layer$ CantHappen | PlayerTurn$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
