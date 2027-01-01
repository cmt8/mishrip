//! D-1559. See docs/rules-notes/d1559-combat-copy-choice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Weaver";
const WATCH: &str = "Name:Test Mist Weaver\nManaCost:2\nTypes:Legendary Enchantment Creature Spirit\nPT:2/2\n\
    T:Mode$ DamageDone | TriggerZones$ Battlefield | ValidSource$ Card.Self,Creature.enchanted+YouCtrl | ValidTarget$ Player | CombatDamage$ True | OptionalDecider$ You | ResolvedLimit$ 1 | Execute$ Twin | TriggerDescription$ Text.\n\
    SVar:Twin:DB$ CopyPermanent | Choices$ Enchantment.nonLegendary+YouCtrl | ChoiceTitle$ Pick a model\n\
    Oracle:Whenever this creature or an enchanted creature you control deals combat damage to a player, you may create a token that's a copy of a nonlegendary enchantment you control. Do this only once each turn.";
const FOX: &str =
    "Name:Test Mist Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Text.";
const SONG: &str = "Name:Test Mist Song\nManaCost:2\nTypes:Enchantment\nK:Shroud\nOracle:Text.";
const AURA: &str = "Name:Test Mist Veil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddToughness$ 1 | Description$ Text.\nOracle:Enchant creature.\n";

fn scene(models: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, FOX, SONG, AURA], &[]),
        1559,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let host = sc.card(A, Battlefield, NAME);
    let fox = sc.card(A, Battlefield, "Test Mist Fox");
    let plain = sc.card(A, Battlefield, "Test Mist Fox");
    let veil = sc.card(if models { A } else { B }, Battlefield, "Test Mist Veil");
    sc.attach(veil, fox);
    let other = sc.card(B, Battlefield, "Test Mist Veil");
    sc.attach(other, host);
    let song = sc.card(if models { A } else { B }, Battlefield, "Test Mist Song");
    let mut g = Script::new(sc.build());
    g.pass_all();
    for attacker in [host, fox, plain] {
        g.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    g.pass_all();
    if g.kind() == ChoiceKind::DeclareBlockers {
        g.respond(Response::Pick(vec![]));
    }
    g.pass_all();
    if g.kind() == ChoiceKind::OrderTriggers {
        g.respond(Response::Order((0..g.options().len()).collect()));
    }
    assert_eq!(g.st.stack.len(), 2);
    let text = rules_text(g.st.card_def(host)).join(" ");
    assert!(
        text.contains("a copy of a nonlegendary enchantment you control"),
        "{text}"
    );
    (g, song, veil, plain)
}
fn may(g: &mut Script, accept: bool) {
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::MayAbility);
    g.pick("answer", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn the_same_dealer_matches_both_clauses_once_and_token_copies_can_attach_elsewhere() {
    let (mut g, song, veil, plain) = scene(true);
    may(&mut g, true);
    assert_eq!(g.kind(), ChoiceKind::ChooseCards);
    assert_eq!(g.options().len(), 2);
    assert!(g.options().contains(&OptionDesc::Card { card: song }));
    let mut restored = Script::new(load_json(&save_json(&g.st)).unwrap());
    for s in [&mut g, &mut restored] {
        s.pick("aura", |_, o| *o == OptionDesc::Card { card: veil });
        assert_eq!(s.kind(), ChoiceKind::AuraHost);
        s.pick("host", |_, o| *o == OptionDesc::Card { card: plain });
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(
            s.st.objects
                .values()
                .any(|o| o.is_token && o.zone == Battlefield && o.attached_to == Some(plain))
        );
    }
    assert_eq!(g.st.state_hash(), restored.st.state_hash());
}
#[test]
fn decline_leaves_the_copy_available_and_shroud_does_not_prevent_a_choice() {
    let (mut g, song, _, _) = scene(true);
    may(&mut g, false);
    may(&mut g, true);
    g.pick("song", |_, o| *o == OptionDesc::Card { card: song });
    assert!(
        g.st.objects
            .values()
            .any(|o| o.is_token && o.zone == Battlefield && o.attached_to.is_none())
    );
    assert!(g.st.stack.is_empty());
}
#[test]
fn a_legendary_source_and_opposing_enchantments_are_not_models() {
    let (mut g, ..) = scene(false);
    g.pass_all().pass_all();
    assert!(g.st.stack.is_empty());
    assert!(!g.st.objects.values().any(|o| o.is_token));
}
#[test]
fn reject_unsupported_prices_selectors_and_combined_instructions() {
    for bad in [
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        WATCH.replace("+YouCtrl | ChoiceTitle", "+OppCtrl | ChoiceTitle"),
        WATCH.replace(
            "ChoiceTitle$ Pick a model",
            "ChoiceTitle$ Pick a model | ValidTgts$ Enchantment",
        ),
        WATCH.replace(
            "ChoiceTitle$ Pick a model",
            "ChoiceTitle$ Pick a model | NumCopies$ 2",
        ),
        WATCH.replace("Do this only once each turn.", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
