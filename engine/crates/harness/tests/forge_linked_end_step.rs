//! D-831. CR 400.7, 404.3, 603.4, 607.2a, 611.2a. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VAULT: &str = "Name:Test Coral Vault\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ File | TriggerDescription$ Text.\n\
SVar:File:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ Effect | StaticAbilities$ Use | Duration$ Permanent | ForgetOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ Clear\n\
SVar:Use:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Empty | CheckSVar$ N | SVarCompare$ GT0 | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Empty:DB$ ChangeZoneAll | ChangeType$ Card.ExiledWithSource | Origin$ Exile | Destination$ Graveyard | RememberChanged$ True | SubAbility$ Burn\n\
SVar:Burn:DB$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ Lost | SubAbility$ Clear\n\
SVar:Lost:Remembered$Amount\nSVar:N:Count$ValidExile Card.ExiledWithSource\n\
Oracle:Whenever a creature you control enters, exile the top card of your library. You may play it for as long as it remains exiled.\\nAt the beginning of your end step, if there are cards exiled with this enchantment, put them into their owners' graveyards. Then this enchantment deals that much damage to each opponent.";
const SMALL: &str = "Name:Test Coral Crab\nManaCost:0\nTypes:Creature Crab\nPT:0/2\nOracle:";
const LIFE: &str = "Name:Test Coral Growth\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
const BREAK: &str = "Name:Test Low Tide\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";
const ASH: &str = "Name:Test Coral Ash\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VAULT, SMALL, LIFE, BREAK, ASH], &[]),
        831,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Coral Vault");
    sc.cards(A, Hand, &["Test Coral Crab"; 3]);
    sc
}
fn enter(s: &mut Script) {
    s.cast("Test Coral Crab").pay().pass_all().pass_all();
}
#[test]
fn cr_404_3_multiple_arrivals_are_ordered_before_damage_to_each_opponent() {
    let mut sc = scene();
    sc.card(A, Exile, "Swamp");
    sc.cards(A, Library, &["Island", "Mountain", "Test Coral Growth"]);
    let mut s = Script::new(sc.build());
    let source = s.find(A, Battlefield, "Test Coral Vault").unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("if there are cards exiled with"), "{text}");
    for _ in 0..3 {
        enter(&mut s);
    }
    assert!(s.can_cast("Test Coral Growth"));
    assert!(!s.has(|s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Swamp")));
    s.cast("Test Coral Growth")
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::OrderGraveyard));
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.st.player(B).life, 40);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let idx = s.events.len();
    for g in [&mut s, &mut replay] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.player(A).life, 41);
        for p in [B, C] {
            assert_eq!(g.st.player(p).life, 38);
        }
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(A, Exile, "Swamp").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[idx..], &replay.events);
}
#[test]
fn cr_603_4_cast_before_the_end_step_or_in_response_to_the_trigger() {
    for respond in [true, false] {
        let mut sc = scene();
        sc.card(A, Library, "Test Coral Growth");
        let mut s = Script::new(sc.build());
        enter(&mut s);
        if respond {
            s.pass_all();
            assert_eq!(s.st.stack.len(), 1);
        }
        s.cast("Test Coral Growth").pay().pass_all().pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn cr_611_2a_a_new_source_has_no_link_but_the_old_permission_survives() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Low Tide", "Test Coral Vault"]);
    sc.card(A, Library, "Test Coral Growth");
    let mut s = Script::new(sc.build());
    enter(&mut s);
    s.cast("Test Low Tide")
        .target("Test Coral Vault")
        .pass_all()
        .cast("Test Coral Vault")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.can_cast("Test Coral Growth"));
}
#[test]
fn cr_607_2a_a_trigger_on_the_stack_keeps_the_old_link() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Low Tide");
    let mut s = Script::new(sc.build());
    enter(&mut s);
    s.pass_all()
        .cast("Test Low Tide")
        .target("Test Coral Vault")
        .pass_all()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.player(B).life, 39);
}
#[test]
fn cr_614_6_replaced_moves_do_not_count_and_exiling_again_breaks_the_link() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Coral Ash");
    let mut s = Script::new(sc.build());
    enter(&mut s);
    let first = s.find(A, Exile, "Forest").unwrap();
    assert!(s.has(|_, o| matches!(o, OptionDesc::PlayLand { card } if *card == first)));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_ne!(s.find(A, Exile, "Forest"), Some(first));
    assert_eq!(s.st.zones.exile.len(), 1);
}
#[test]
fn reject_unpaired_moves_other_thresholds_and_other_exile_filters() {
    for bad in [
        VAULT.replace("GT0", "GT2"),
        VAULT.replace("Card.ExiledWithSource", "Card.IsRemembered"),
        VAULT.replace("Destination$ Graveyard", "Destination$ Hand"),
        VAULT.replace("ChangeType$ Card.ExiledWithSource", "ChangeType$ Card"),
        VAULT.replace("CheckSVar$ N | SVarCompare$ GT0 | ", ""),
        VAULT.replace("End of Turn", "Upkeep"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
