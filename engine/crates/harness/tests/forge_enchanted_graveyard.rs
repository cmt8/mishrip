//! D-1097. A turn's graveyard entries remain countable after departure.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Dredging Net";
const NET:&str="Name:Test Dredging Net
ManaCost:0
Types:Enchantment Aura
K:Enchant:Player
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | Execute$ Sink | TriggerDescription$ Text.
SVar:Sink:DB$ Mill | Defined$ Player.EnchantedBy | NumCards$ Size
SVar:Size:Count$ThisTurnEntered_Graveyard_Card.EnchantedPlayerOwn+!token
Oracle:Text.";
const MILL: &str = "Name:Test Net Drag\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Net Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Net Clear\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Net Sweep\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FLOCK: &str = "Name:Test Net Flock\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_net_bird | TokenAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Net Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const TAKE: &str = "Name:Test Net Catch\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[NET, MILL, BREAK, CLEAR, SWEEP, FLOCK, BIRD, TAKE],
            &[(
                "test_net_bird",
                "Name:Test Net Bird Token\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:Text.",
            )],
        ),
        1097,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn order(s: &mut Script) {
    while matches!(
        s.kind(),
        ChoiceKind::OrderGraveyard | ChoiceKind::OrderTriggers
    ) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn removed_curse_uses_its_previous_host_and_counts_new_and_departed_cards() {
    let mut sc = scene();
    sc.card(B, Graveyard, "Island");
    sc.cards(
        A,
        Hand,
        &[
            "Test Net Drag",
            "Test Net Drag",
            "Test Net Break",
            "Test Net Clear",
            NAME,
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("enchanted player mills") && text.contains("from anywhere this turn"),
        "{text}"
    );
    s.cast("Test Net Drag").target_player(B).pass_all();
    s.cast(NAME).target_player(B).pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    let old = s.find(B, Graveyard, "Forest").unwrap();
    s.cast("Test Net Clear").target_object(old).pass_all();
    s.cast("Test Net Break").target(NAME).pass_all();
    s.cast("Test Net Drag").target_player(B).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.zones.libraries[1].len(), 10);
    let mark = s.events.len();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        order(game);
        assert_eq!(game.st.zones.libraries[1].len(), 8);
        assert_eq!(game.st.zones.libraries[0].len(), 12);
        assert_eq!(game.st.zones.libraries[2].len(), 12);
    }
    assert_eq!(&s.events[mark..], copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn count_owned_cards_even_if_stolen_but_never_tokens() {
    for (player, count) in [(A, 3), (B, 1), (C, 0)] {
        let mut sc = scene();
        let net = sc.card(C, Battlefield, NAME);
        sc.attach_to_player(net, player);
        sc.cards(
            A,
            Hand,
            &["Test Net Flock", "Test Net Sweep", "Test Net Catch"],
        );
        let bird = sc.card(B, Battlefield, "Test Net Bird");
        let mut s = Script::new(sc.build());
        s.cast("Test Net Catch").target_object(bird).pass_all();
        s.cast("Test Net Flock").pass_all();
        s.cast("Test Net Sweep").pass_all();
        order(&mut s);
        assert!(s.find(B, Graveyard, "Test Net Bird").is_some());
        s.pass_all().pass_all();
        order(&mut s);
        assert_eq!(s.st.zones.libraries[player.index()].len(), 12 - count);
    }
}
#[test]
fn two_auras_recount_between_resolutions() {
    let mut sc = scene();
    for owner in [A, C] {
        let net = sc.card(owner, Battlefield, NAME);
        sc.attach_to_player(net, B);
    }
    sc.card(A, Hand, "Test Net Drag");
    let mut s = Script::new(sc.build());
    s.cast("Test Net Drag")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.zones.libraries[1].len(), 10);
    s.pass_all();
    order(&mut s);
    assert_eq!(s.st.zones.libraries[1].len(), 8);
}
#[test]
fn only_player_auras_bind_this_count_to_the_milling_player() {
    for bad in [
        NET.replace("Enchant:Player", "Enchant:Creature"),
        NET.replace("Player.EnchantedBy", "You"),
        NET.replace("EnchantedPlayerOwn", "EnchantedPlayerCtrl"),
        NET.replace("Graveyard_Card", "Hand_Card"),
        NET.replace("Defined$ Player.EnchantedBy", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
