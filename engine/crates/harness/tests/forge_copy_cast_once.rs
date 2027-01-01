//! D-2285. See docs/rules-notes/d2285-haste-on-spell-copies.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Ember Loom\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ IgnoreLegendRule | ValidCard$ Spider.YouCtrl | Description$ Text.\n\
T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromYourHand | ValidActivatingPlayer$ You | Execute$ Repeat | TriggerZones$ Battlefield | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Repeat:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True | RememberNewCard$ True | SubAbility$ Rush\n\
SVar:Rush:DB$ Animate | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Permanent | Keywords$ Haste | Duration$ Permanent | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:You may choose new targets for the copy. Do this only once each turn.";
const WEB: &str = "Name:Test Spider Spell\nManaCost:0\nTypes:Instant\n\
A:SP$ Animate | ValidTgts$ Creature | Types$ Spider | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Ember Gate\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const SCOUT: &str =
    "Name:Test Ember Scout\nManaCost:0\nTypes:Legendary Creature Spider\nPT:1/2\nOracle:";
const MAGE: &str =
    "Name:Test Ember Mage\nManaCost:0\nTypes:Legendary Creature Druid\nPT:1/2\nOracle:";
const IMAGE: &str = "Name:Test Ember Image\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Ember Shock\nManaCost:0\nTypes:Instant\nK:Flashback:0\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Ember Stop\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, WEB, GATE, SCOUT, MAGE, IMAGE, BOLT, DENY], &[]),
        2285,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Ember Gate");
    let loom = sc.card(A, Battlefield, "Test Ember Loom");
    sc.cards(A, Graveyard, &["Test Ember Shock"; 4]);
    sc.card(A, Graveyard, "Test Ember Scout");
    sc.cards(
        A,
        Hand,
        &["Test Ember Image", "Test Ember Shock", "Test Ember Stop"],
    );
    (sc, loom)
}

fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn haste_follows_a_permanent_spell_but_is_not_inherited_by_new_copies() {
    let (sc, loom) = scene();
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(loom)).join(" ");
    assert!(
        words.contains("copy gains haste")
            && words.contains("only once each turn")
            && !words.contains("sacrifice"),
        "{words}"
    );
    s.cast("Test Ember Scout")
        .pay()
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.stack.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        let token = copies(g)[0];
        assert!(chars(&g.st, token).has(Keyword::Haste));
        let original = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.name(id) == "Test Ember Scout" && !g.st.object(id).is_token)
            .unwrap();
        assert!(!chars(&g.st, original).has(Keyword::Haste));
        g.cast("Test Ember Image").target_object(token).pass_all();
        let later = copies(g).into_iter().find(|&id| id != token).unwrap();
        assert!(!chars(&g.st, later).has(Keyword::Haste));
        for _ in 0..50 {
            if g.st.turn.step == Step::End {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => {
                    g.pass();
                }
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    g.respond(Response::Pick(vec![]));
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(g.st.turn.step, Step::End);
        assert!(g.st.stack.is_empty());
        assert_eq!(copies(g).len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_copy_uses_the_countered_spells_last_known_values() {
    let (sc, _) = scene();
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Scout").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Ember Stop")
        .target_object(original)
        .pass_all()
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Ember Scout").is_some());
    assert!(chars(&s.st, copies(&s)[0]).has(Keyword::Haste));
}

#[test]
fn decline_preserves_the_action_but_accepting_consumes_queued_and_future_copies() {
    let (sc, loom) = scene();
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Shock").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 39);
    s.cast_with("Test Ember Shock")
        .target_player(B)
        .pay()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    for _ in 0..2 {
        s.cast_with("Test Ember Shock").target_player(B).pay();
    }
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all().pick("copy", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_player(A)
        .pass_all()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (39, 36));
    s.cast_with("Test Ember Shock").target_player(B).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==loom)),
        3
    );
}

#[test]
fn the_exempt_spider_is_excluded_from_the_legend_choice() {
    let (mut sc, _) = scene();
    let mage = sc.card(A, Battlefield, "Test Ember Mage");
    sc.cards(
        A,
        Hand,
        &["Test Spider Spell", "Test Ember Mage", "Test Ember Mage"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Spider Spell").target_object(mage).pass_all();
    for _ in 0..2 {
        s.cast("Test Ember Mage").pay().pass_all();
    }
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| *o == OptionDesc::Card { card: mage }));
}

#[test]
fn reject_unsupported_copy_grants_or_action_limits() {
    assert!(forge_test_blockers(LENS).is_empty());
    for (was, now) in [
        ("Keywords$ Haste", "Keywords$ Flying"),
        ("Duration$ Permanent", "Duration$ EOT"),
        ("ConditionPresent$ Permanent", "ConditionPresent$ Creature"),
        ("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        (" | OptionalDecider$ You", ""),
        (" | ResolvedLimit$ 1", ""),
    ] {
        assert!(
            !forge_test_blockers(&LENS.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}

// D-2632. Copy a permanent spell with a copiable change.
const FOUNDRY: &str = "Name:Test Echo Foundry\nManaCost:2\nTypes:Artifact\n\
T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Artifact | ValidActivatingPlayer$ You | Execute$ Echo | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | NonLegendary$ True\nOracle:Do this only once each turn.";
const FIGURE: &str = "Name:Test Brass Keeper\nManaCost:0\nTypes:Legendary Artifact Creature Construct\nPT:1/1\nK:Flash\nOracle:Flash";
const COIN: &str = "Name:Test Echo Coin\nManaCost:0\nTypes:Artifact\nK:Flash\nOracle:Flash";
fn foundry() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOUNDRY, COIN, FIGURE, DENY, SCOUT, IMAGE], &[]),
        2632,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Brass Keeper",
            "Test Echo Coin",
            "Test Echo Coin",
            "Test Echo Coin",
            "Test Ember Scout",
            "Test Ember Stop",
            "Test Ember Image",
        ],
    );
    sc.card(B, Hand, "Test Echo Coin");
    let foundry = sc.card(A, Battlefield, "Test Echo Foundry");
    (sc, foundry)
}
#[test]
fn cr_707_9b_nonlegendary_is_inherited_by_the_next_copy_but_never_the_original() {
    use card_model::Supertype;
    let (sc, source) = foundry();
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("artifact spell")
            && text.contains("legendary")
            && text.contains("only once each turn"),
        "{text}"
    );
    s.cast("Test Brass Keeper")
        .pay()
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.stack.len(), 2);
    let copy = s.st.stack[1].id;
    assert!(s.st.object(copy).spell_copy);
    assert!(
        !chars(&s.st, copy)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    s.pass_all().pass_all();
    assert_eq!(copies(&s).len(), 1);
    let token = copies(&s)[0];
    let original =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != source && !s.st.object(id).is_token)
            .unwrap();
    assert!(
        chars(&s.st, original)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    s.cast("Test Ember Image").target_object(token).pass_all();
    assert_eq!(copies(&s).len(), 2);
    assert!(
        copies(&s)
            .iter()
            .all(|&id| !chars(&s.st, id).supertypes.contains(&Supertype::Legendary))
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source:id,..}if *id==source)),
        1
    );
}
#[test]
fn cr_603_2h_declining_keeps_an_option_and_accepting_consumes_the_pending_action() {
    let (sc, source) = foundry();
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Scout").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast("Test Echo Coin").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .cast("Test Echo Coin")
        .pay()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline)
        .pass_all();
    s.cast("Test Echo Coin")
        .pay()
        .cast("Test Brass Keeper")
        .pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick("copy", |_, o| *o == OptionDesc::Accept);
        let copy = game.st.stack.last().unwrap().id;
        game.cast("Test Ember Stop").target_object(copy).pass_all();
        assert!(!game.st.objects.contains_key(&copy));
        game.pass_all().pass_all().pass_all();
        assert!(copies(game).is_empty());
        game.cast("Test Echo Coin").pay();
        assert_eq!(game.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source)),
        3
    );
}
#[test]
fn cr_608_2h_a_countered_original_does_not_prevent_the_nonlegendary_copy() {
    let (sc, _) = foundry();
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Keeper").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Ember Stop")
        .target_object(original)
        .pass_all()
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Brass Keeper").is_some());
    assert_eq!(copies(&s).len(), 1);
    assert!(
        !chars(&s.st, copies(&s)[0])
            .supertypes
            .contains(&card_model::Supertype::Legendary)
    );
}
#[test]
fn an_optional_nonlegendary_spell_copy_needs_the_cast_event_and_one_unchanged_set_of_targets() {
    for bad in [
        FOUNDRY.replace("ValidCard$ Artifact", "ValidCard$ Instant"),
        FOUNDRY.replace("NonLegendary$ True", "NonLegendary$ True | Amount$ 2"),
        FOUNDRY.replace(
            "NonLegendary$ True",
            "NonLegendary$ True | MayChooseTarget$ True",
        ),
        FOUNDRY.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        FOUNDRY.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_copy_action_resets_on_the_next_players_turn() {
    let (mut sc, _) = foundry();
    sc.turn(A, Step::End);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Coin")
        .pay()
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept)
        .pass_all()
        .pass_all();
    assert_eq!(copies(&s).len(), 1);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    s.pass()
        .cast("Test Echo Coin")
        .pay()
        .pass_all()
        .pick("copy again", |_, o| *o == OptionDesc::Accept)
        .pass_all()
        .pass_all();
    assert_eq!(copies(&s).len(), 2);
}
