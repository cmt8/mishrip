//! D-737. A delayed action about the entire group of token copies.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, Primitive, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fleeting Echoes";
const SPELL: &str = "Name:Test Fleeting Echoes\nManaCost:R\nTypes:Sorcery\nK:Strive:1 R\n\
A:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ M | AddKeywords$ Haste | AtEOT$ Exile | SpellDescription$ Text.\n\
SVar:M:Count$Valid Creature.YouCtrl\nOracle:Choose any number of target creatures you control. Copy each as a token, except it has haste. Exile those tokens at the beginning of the next end step.";
const FOX: &str = "Name:Test Frost Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nOracle:";
const LYNX: &str = "Name:Test Ember Lynx\nManaCost:2\nTypes:Creature Cat\nPT:3/2\nOracle:";
const DOUBLE: &str = "Name:Test Double Echo\nManaCost:2\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
SVar:Repl:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const COPY: &str = "Name:Test Lasting Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Recede\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn cast(double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX, LYNX, DOUBLE, COPY, BOUNCE], &[]),
        737,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 3);
    }
    sc.cards(
        A,
        Battlefield,
        &[
            "Mountain",
            "Mountain",
            "Mountain",
            "Test Frost Fox",
            "Test Ember Lynx",
        ],
    );
    if double {
        sc.card(A, Battlefield, "Test Double Echo");
    }
    sc.cards(A, Hand, &[NAME, "Test Lasting Echo", "Test Recede"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target creatures you control")
            && text.contains("has haste")
            && text.contains("next end step")
            && text.contains("exile those tokens"),
        "{text}"
    );
    s.cast(NAME)
        .target("Test Frost Fox")
        .target("Test Ember Lynx")
        .pay();
    s
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn replacement_copies_are_all_exiled_by_one_delayed_ability() {
    let mut s = cast(true);
    s.pass_all();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids.iter()
            .filter(|&&id| chars(&s.st, id).name == "Test Frost Fox")
            .count(),
        2
    );
    assert!(ids.iter().all(|&id| chars(&s.st, id).has(Keyword::Haste)));
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 4);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pass_all();
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert!(tokens(game).is_empty());
        assert!(game.find(A, Battlefield, "Test Ember Lynx").is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn lost_target_is_skipped_and_a_later_copy_keeps_haste_without_exile() {
    let mut s = cast(false);
    s.cast("Test Recede")
        .target("Test Frost Fox")
        .pass_all()
        .pass_all();
    let first = tokens(&s);
    assert_eq!(first.len(), 1);
    assert_eq!(chars(&s.st, first[0]).name, "Test Ember Lynx");
    s.cast("Test Lasting Echo")
        .target_object(first[0])
        .pass_all();
    assert_eq!(tokens(&s).len(), 2);
    s.pass_all().pass_all();
    let surviving = tokens(&s);
    assert_eq!(surviving.len(), 1);
    assert_ne!(first, surviving);
    assert!(chars(&s.st, surviving[0]).has(Keyword::Haste));
}
#[test]
fn no_chosen_creatures_produces_no_tokens() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX], &[]),
        737,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Mountain", "Test Frost Fox"]);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.respond(Response::Pick(Vec::new())).pay().pass_all();
    assert!(tokens(&s).is_empty());
}
#[test]
fn incompatible_group_bounds_and_players_remain_blocked() {
    for bad in [
        SPELL.replace("Count$Valid Creature.YouCtrl", "Count$Valid Artifact"),
        SPELL
            .replace("Creature.YouCtrl", "Player")
            .replace("Count$Valid Player", "PlayerCountPlayers$Amount"),
        SPELL.replace("AtEOT$ Exile", "AtEOT$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1710. A single targeted instruction becomes non-targeted when overloaded.
const GALLERY: &str = "Name:Test Foundry Gallery\nManaCost:0\nTypes:Sorcery\nK:Overload:1\n\
A:SP$ CopyPermanent | ValidTgts$ Creature.Artifact+YouCtrl | TgtPrompt$ Choose one | SpellDescription$ Text.\nOracle:Create a token that's a copy of target artifact creature you control. Overload {1}";
const MODEL: &str = "Name:Test Clay Dog\nManaCost:0\nTypes:Artifact Creature Dog\nPT:1/2\nOracle:";
const HIDDEN: &str =
    "Name:Test Mist Dog\nManaCost:0\nTypes:Artifact Creature Dog\nPT:2/2\nK:Shroud\nOracle:Shroud";
fn gallery() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GALLERY, MODEL, HIDDEN, DOUBLE, BOUNCE, FOX], &[]),
        1710,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Foundry Gallery");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Clay Dog");
    sc.card(A, Battlefield, "Test Frost Fox");
    sc
}
#[test]
fn cr_702_96b_overloaded_copies_ignore_shroud_and_observe_one_set_at_resolution() {
    let mut sc = gallery();
    sc.cards(A, Battlefield, &["Test Mist Dog", "Test Double Echo"]);
    let dog = sc.card(A, Battlefield, "Test Clay Dog");
    sc.card(A, Hand, "Test Recede");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Foundry Gallery").pay();
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(tokens(&s).len(), 4);
    assert_eq!(
        tokens(&s)
            .iter()
            .filter(|&&id| s.name(id) == "Test Clay Dog")
            .count(),
        2
    );
    replay
        .cast("Test Recede")
        .target_object(dog)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(tokens(&replay).len(), 2);
    assert!(
        tokens(&replay)
            .iter()
            .all(|&id| chars(&replay.st, id).has(Keyword::Shroud))
    );
}
#[test]
fn cr_608_2b_regular_copy_needs_a_legal_target() {
    let s = Script::new(gallery().build());
    assert!(!s.can_cast("Test Foundry Gallery"));
    assert!(s.can_cast_with("Test Foundry Gallery"));
    let mut sc = gallery();
    sc.card(A, Battlefield, "Test Mist Dog");
    let dog = sc.card(A, Battlefield, "Test Clay Dog");
    sc.card(A, Hand, "Test Recede");
    let mut s = Script::new(sc.build());
    s.cast("Test Foundry Gallery");
    assert_eq!(s.options().len(), 1);
    s.target_object(dog).pay();
    let mut replay = Script::new(s.st.clone());
    s.pass_all();
    assert_eq!(tokens(&s).len(), 1);
    assert_eq!(s.name(tokens(&s)[0]), "Test Clay Dog");
    replay
        .cast("Test Recede")
        .target_object(dog)
        .pay()
        .pass_all()
        .pass_all();
    assert!(tokens(&replay).is_empty());
    for extra in ["TargetMax$ 2", "AddKeywords$ Haste", "ValidZone$ Graveyard"] {
        let bad = GALLERY.replace("SpellDescription$", &format!("{extra} | SpellDescription$"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2619. The cap applies to the original targets. Haste is granted
// separately and the delay follows the tokens made in this one event.
const ECHO:&str="Name:Test Fleeting Double
ManaCost:0
Types:Sorcery
A:SP$ CopyPermanent | ValidTgts$ Creature.YouDontCtrl | TargetMin$ 0 | TargetMax$ 2 | PumpKeywords$ Haste | AtEOT$ Exile
Oracle:Text.";
fn start_bounded(double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ECHO, FOX, LYNX, BOUNCE, COPY, DOUBLE, MODEL], &[]),
        2619,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.cards(
        B,
        Battlefield,
        &["Test Frost Fox", "Test Ember Lynx", "Test Clay Dog"],
    );
    sc.card(A, Battlefield, "Test Frost Fox");
    sc.cards(
        A,
        Hand,
        &["Test Fleeting Double", "Test Recede", "Test Lasting Echo"],
    );
    if double {
        sc.card(A, Battlefield, "Test Double Echo");
    }
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Hand, "Test Fleeting Double").unwrap())).join(" ");
    assert!(
        text.contains("up to two target creatures")
            && text.contains("Those tokens gain haste")
            && text.contains("exile those tokens")
            && !text.contains("any number"),
        "{text}"
    );
    let own = s.find(A, Battlefield, "Test Frost Fox").unwrap();
    s.cast("Test Fleeting Double");
    assert_eq!(s.options().len(), 3);
    assert!(!s.options().contains(&engine_core::OptionDesc::Target {
        target: engine_core::stack::Target::Object(own)
    }));
    s
}
#[test]
fn the_bound_and_distinctness_apply_before_token_replacement() {
    let mut s = start_bounded(true);
    s.target("Test Frost Fox");
    assert_eq!(s.options().len(), 2);
    s.target("Test Ember Lynx");
    assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(tokens(&s).len(), 4);
    assert!(
        tokens(&s)
            .iter()
            .all(|&id| chars(&s.st, id).has(Keyword::Haste))
    );
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 4);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(tokens(g).is_empty());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn only_the_remaining_target_is_copied_and_a_later_copy_is_persistent_without_haste() {
    let mut s = start_bounded(false);
    s.target("Test Frost Fox").target("Test Ember Lynx");
    s.cast("Test Recede")
        .target("Test Ember Lynx")
        .pass_all()
        .pass_all();
    let one = tokens(&s);
    assert_eq!(one.len(), 1);
    assert_eq!(chars(&s.st, one[0]).name, "Test Frost Fox");
    assert!(chars(&s.st, one[0]).has(Keyword::Haste));
    s.cast("Test Lasting Echo").target_object(one[0]).pass_all();
    assert_eq!(tokens(&s).len(), 2);
    s.pass_all().pass_all();
    let survivor = tokens(&s);
    assert_eq!(survivor.len(), 1);
    assert!(!chars(&s.st, survivor[0]).has(Keyword::Haste));
}
#[test]
fn a_fixed_cap_does_not_require_a_target_or_fill_an_empty_slot() {
    for pick in [false, true] {
        let mut s = start_bounded(false);
        if pick {
            s.target("Test Ember Lynx");
        }
        s.respond(Response::Pick(Vec::new())).pass_all();
        assert_eq!(tokens(&s).len(), usize::from(pick));
    }
    for bad in [
        ECHO.replace("Creature.YouDontCtrl", "Player"),
        ECHO.replace("TargetMin$ 0", "TargetMin$ 2"),
        ECHO.replace("Exile", "Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
